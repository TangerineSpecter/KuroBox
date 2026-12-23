use tauri::{AppHandle, Manager};

/// 使用纯 Rust `resvg` 将动态生成的 SVG 光栅化为 256x256 RGBA，实时替换 Windows 窗口与任务栏图标。
pub fn set_app_icon_svg(app: Option<&AppHandle>, svg_bytes: &[u8]) -> Result<(), String> {
    let Some(app) = app else {
        return Ok(());
    };
    if svg_bytes.is_empty() {
        return Err("应用图标 SVG 数据为空".into());
    }
    if svg_bytes.len() > 2 * 1024 * 1024 {
        return Err("应用图标 SVG 数据超出大小限制".into());
    }

    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(svg_bytes, &opt)
        .map_err(|e| format!("解析应用图标 SVG 失败: {e}"))?;

    let target_size: u32 = 256;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(target_size, target_size)
        .ok_or_else(|| "创建图标画布失败".to_string())?;

    let svg_size = tree.size();
    let w = svg_size.width().max(1.0);
    let h = svg_size.height().max(1.0);
    let scale = (target_size as f32 / w).min(target_size as f32 / h);
    let tx = (target_size as f32 - w * scale) * 0.5;
    let ty = (target_size as f32 - h * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // tiny-skia 输出预乘 RGBA，转换为直通 RGBA 供 Tauri Image 使用
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u16 * 255) / a as u16).min(255) as u8;
            px[1] = ((px[1] as u16 * 255) / a as u16).min(255) as u8;
            px[2] = ((px[2] as u16 * 255) / a as u16).min(255) as u8;
        }
    }

    let icon = tauri::image::Image::new_owned(rgba, target_size, target_size);
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_icon(icon)
            .map_err(|e| format!("设置 Windows 窗口图标失败: {e}"))?;
    }
    Ok(())
}
