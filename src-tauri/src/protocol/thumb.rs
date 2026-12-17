use crate::ffi::swift_bridge;
use crate::state::AppState;
use std::path::{Path, PathBuf};
use tauri::http::{header, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// Tauri 2.0 异步自定义缩略图协议：`thumb://localhost/{asset_id}`
/// 严禁通过 invoke 传输 Base64；独立线程池按需读取缓存或调用 Swift ImageIO/PhotoKit 硬件生成 384px 缩略图。
pub fn handle_thumb_protocol<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    let uri_path = request.uri().path().trim_start_matches('/').to_string();

    tauri::async_runtime::spawn_blocking(move || {
        let Ok(asset_id) = uri_path.split('?').next().unwrap_or("").parse::<i64>() else {
            responder.respond(build_error_response(StatusCode::BAD_REQUEST, "invalid asset id"));
            return;
        };

        let state = app.state::<AppState>();
        let cache_file = state.thumb_cache_path(asset_id);

        // 1. 优先命中本地磁盘缩略图缓存
        if let Ok(bytes) = std::fs::read(&cache_file) {
            responder.respond(build_image_response("image/jpeg", bytes));
            return;
        }

        // 2. 缓存未命中：查数据库并按数据源生成 384px 硬件缩略图
        let Ok(Some((source_type, external_id, media_type, _is_cloud))) =
            state.db.get_asset_source_info(asset_id)
        else {
            responder.respond(build_error_response(StatusCode::NOT_FOUND, "asset not found"));
            return;
        };

        if let Some(jpeg_bytes) =
            generate_and_cache_thumbnail(&source_type, &external_id, &media_type, &cache_file)
        {
            responder.respond(build_image_response("image/jpeg", jpeg_bytes));
            return;
        }

        // 3. 视频或无法解码文件回退轻量占位图，避免 UI 破图
        let svg = placeholder_svg(media_type == "video");
        responder.respond(build_image_response("image/svg+xml", svg.into_bytes()));
    });
}

/// 供流水线 Stage 2 与 thumb:// 协议复用的缩略图解码与落盘缓存逻辑。
pub fn generate_and_cache_thumbnail(
    source_type: &str,
    external_id: &str,
    media_type: &str,
    cache_file: &Path,
) -> Option<Vec<u8>> {
    if let Ok(existing) = std::fs::read(cache_file) {
        return Some(existing);
    }

    let bytes = if source_type == "photokit" {
        // 两阶段拉取（架构方案 3.2）：阶段 1 严格 0 流量本地 proxy；仅返回 -20 云端缺失时按 384px 兜底
        match swift_bridge::fetch_photokit_thumbnail(external_id, 384, false) {
            Ok(b) => Some(b),
            Err(-20) => swift_bridge::fetch_photokit_thumbnail(external_id, 384, true).ok(),
            Err(_) => None,
        }
    } else {
        if media_type == "video" {
            // 本地视频使用 AVFoundation 截取单帧封面（绝不整片解码）
            swift_bridge::decode_video_thumbnail(external_id, 384)
                .ok()
                .or_else(|| swift_bridge::decode_local_thumbnail(external_id, 384).ok())
        } else {
            swift_bridge::decode_local_thumbnail(external_id, 384)
                .ok()
                .or_else(|| fallback_rust_decode_thumbnail(Path::new(external_id)))
        }
    }?;

    if let Some(parent) = cache_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(cache_file, &bytes);
    Some(bytes)
}

fn fallback_rust_decode_thumbnail(path: &Path) -> Option<Vec<u8>> {
    let img = image::open(path).ok()?;
    let thumb = img.thumbnail(384, 384);
    let mut cursor = std::io::Cursor::new(Vec::new());
    thumb
        .write_to(&mut cursor, image::ImageFormat::Jpeg)
        .ok()?;
    Some(cursor.into_inner())
}

pub fn thumb_cache_file(cache_dir: &Path, asset_id: i64) -> PathBuf {
    cache_dir.join(format!("{asset_id}.jpg"))
}

fn build_image_response(content_type: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn build_error_response(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn placeholder_svg(is_video: bool) -> String {
    if is_video {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 384 256"><rect width="384" height="256" fill="#23211C"/><rect x="132" y="76" width="120" height="104" rx="18" fill="#322F28" stroke="#5A5347" stroke-width="2"/><path d="M178 106 L220 128 L178 150 Z" fill="#D6B86C"/></svg>"##.to_string()
    } else {
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 384 256"><rect width="384" height="256" fill="#EAE3D2"/><circle cx="152" cy="108" r="22" fill="#D6B86C"/><path d="M84 198 L164 128 L224 176 L264 142 L316 198 Z" fill="#A95140" opacity="0.82"/></svg>"##.to_string()
    }
}
