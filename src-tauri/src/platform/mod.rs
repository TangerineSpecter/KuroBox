//! 跨平台系统与 AI 能力抽象层。
//! macOS 保持转发至 `ffi::swift_bridge`（Apple Silicon 原生加速），
//! Windows 走 `platform::windows`（Win32/WIC/Shell + ONNX Runtime DirectML/CPU + PP-OCRv4）。

pub mod exif_util;
pub mod net;
pub mod raw_preview;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use crate::ffi::swift_bridge::{BridgeCapabilities, FaceAnalysis, MediaMetadata, VisionAnalysis};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// 规范化本地路径：macOS 保持原路径（避免展开 `/var -> /private/var` 及软链接造成重复入库）；
/// Windows 下剥离 `\\?\` 长路径前缀，避免前端显示异常或重复入库。
pub fn normalize_local_path(path: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        dunce::canonicalize(path).unwrap_or_else(|_| dunce::simplified(path).to_path_buf())
    }
    #[cfg(not(target_os = "windows"))]
    {
        path.to_path_buf()
    }
}

/// 判断文件是否为云端按需占位符（Windows OneDrive / iCloud for Windows Files On-Demand）。
pub fn is_cloud_placeholder(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::fs::is_cloud_placeholder(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        false
    }
}

/// 跨平台读取媒体元数据（EXIF / 视频尺寸与时长）。
pub fn read_media_metadata(file_path: &str, is_video: bool) -> Result<MediaMetadata, String> {
    #[cfg(target_os = "macos")]
    {
        macos::read_media_metadata(file_path, is_video)
    }
    #[cfg(target_os = "windows")]
    {
        windows::media::read_media_metadata(file_path, is_video)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if is_video {
            Ok(MediaMetadata::default())
        } else {
            exif_util::read_image_metadata_rust(Path::new(file_path))
        }
    }
}

/// 跨平台解码本地图片缩略图（JPEG 字节流，已自动扶正 EXIF Orientation）。
pub fn decode_local_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::decode_local_thumbnail(file_path, max_pixel_size)
    }
    #[cfg(target_os = "windows")]
    {
        windows::media::decode_local_thumbnail(file_path, max_pixel_size)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        decode_thumbnail_rust_oriented(Path::new(file_path), max_pixel_size)
    }
}

/// 跨平台解码本地视频首帧封面缩略图（JPEG 字节流）。
pub fn decode_video_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::decode_video_thumbnail(file_path, max_pixel_size)
    }
    #[cfg(target_os = "windows")]
    {
        windows::media::decode_video_thumbnail(file_path, max_pixel_size)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (file_path, max_pixel_size);
        Err("当前平台暂不支持视频封面解码".into())
    }
}

/// 纯 Rust 带 EXIF Orientation 扶正的缩略图 JPEG 编码回退实现。
pub fn decode_thumbnail_rust_oriented(path: &Path, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let img = exif_util::open_image_oriented(path)?;
    let thumb = img.thumbnail(max_pixel_size.max(64), max_pixel_size.max(64));
    let mut cursor = std::io::Cursor::new(Vec::new());
    thumb
        .to_rgb8()
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

/// 跨平台视觉综合分析（特征向量、美学/工具图、场景标签、条码、OCR）。
pub fn analyze_image_vision(
    image_bytes: &[u8],
    run_ocr: bool,
    tags_only: bool,
    classify: bool,
) -> Result<VisionAnalysis, String> {
    #[cfg(target_os = "macos")]
    {
        macos::analyze_image_vision(image_bytes, run_ocr, tags_only, classify)
    }
    #[cfg(target_os = "windows")]
    {
        windows::vision::analyze_image_vision(image_bytes, run_ocr, tags_only, classify)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (image_bytes, run_ocr, tags_only, classify);
        Err("当前平台不支持视觉分析".into())
    }
}

/// 跨平台轻量美学评分与工具图判定。
pub fn score_image_aesthetics(image_bytes: &[u8]) -> Result<(f32, bool), String> {
    #[cfg(target_os = "macos")]
    {
        macos::score_image_aesthetics(image_bytes)
    }
    #[cfg(target_os = "windows")]
    {
        windows::vision::score_image_aesthetics(image_bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = image_bytes;
        Err("当前平台不支持美学评分".into())
    }
}

/// 跨平台人脸质量/闭眼/微笑分析。
pub fn analyze_faces(image_bytes: &[u8]) -> Result<FaceAnalysis, String> {
    #[cfg(target_os = "macos")]
    {
        macos::analyze_faces(image_bytes)
    }
    #[cfg(target_os = "windows")]
    {
        windows::vision::analyze_faces(image_bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = image_bytes;
        Ok(FaceAnalysis::default())
    }
}

/// 跨平台全文 OCR 文字识别（上限 4000 字符，按换行拼接）。
pub fn recognize_text_only(image_bytes: &[u8]) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::recognize_text_only(image_bytes)
    }
    #[cfg(target_os = "windows")]
    {
        windows::ocr::recognize_text_only(image_bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = image_bytes;
        Err("当前平台不支持 OCR 文字识别".into())
    }
}

/// 跨平台应用动态 SVG 图标设置。
pub fn set_app_icon_svg(app: Option<&AppHandle>, svg_bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        macos::set_app_icon_svg(svg_bytes)
    }
    #[cfg(target_os = "windows")]
    {
        windows::icon::set_app_icon_svg(app, svg_bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (app, svg_bytes);
        Ok(())
    }
}

/// 在系统文件管理器中定位并高亮文件。
pub fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("文件不存在或已被移动".into());
    }
    #[cfg(target_os = "macos")]
    {
        macos::reveal_in_file_manager(path)
    }
    #[cfg(target_os = "windows")]
    {
        windows::fs::reveal_in_file_manager(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        Ok(())
    }
}

/// 打开指定目录（用于导出完成后展示目标文件夹）。
pub fn open_directory(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/open").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let explorer = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"))
            .join("explorer.exe");
        let _ = std::process::Command::new(explorer).arg(path).spawn();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
    }
}

/// 安全移入系统回收站/废纸篓（Windows 下针对偶发文件句柄占用自动短重试）。
pub fn move_to_trash(path: impl AsRef<Path>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let p = path.as_ref();
        let mut last_err = String::new();
        for attempt in 0..3 {
            match trash::delete(p) {
                Ok(_) => return Ok(()),
                Err(e) => {
                    last_err = e.to_string();
                    if attempt < 2 {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                    }
                }
            }
        }
        Err(format!("无法移入回收站（文件可能正被其他程序占用）：{last_err}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        trash::delete(path).map_err(|e| e.to_string())
    }
}

/// 查询底层平台桥接能力摘要。
pub fn get_bridge_capabilities() -> BridgeCapabilities {
    #[cfg(target_os = "macos")]
    {
        macos::get_bridge_capabilities()
    }
    #[cfg(target_os = "windows")]
    {
        windows::get_bridge_capabilities()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        BridgeCapabilities {
            bridge_version: "cross-platform".into(),
            os_version: std::env::consts::OS.into(),
            supports_aesthetics_v15: false,
            supports_foundation_models: false,
            photo_kit_auth_status: -1,
        }
    }
}

/// 返回当前 AI 推理后端标识。
pub fn ai_backend_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "coreml-vision"
    }
    #[cfg(target_os = "windows")]
    {
        windows::ort_util::active_backend_name()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "ort-cpu"
    }
}
