use crate::ffi::swift_bridge;
use crate::platform;
use crate::state::AppState;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use tauri::http::{header, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use std::sync::atomic::{AtomicBool, Ordering};
static OFFLINE: AtomicBool = AtomicBool::new(false);
pub fn set_offline(offline: bool) {
    OFFLINE.store(offline, Ordering::Relaxed);
}
pub fn offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// 生成跨平台自定义缩略图协议 URL：
/// - macOS / WKWebView: `thumb://localhost/{id}`
/// - Windows / WebView2: `http://thumb.localhost/{id}`
pub fn thumb_url(id: i64) -> String {
    #[cfg(target_os = "windows")]
    {
        format!("http://thumb.localhost/{id}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("thumb://localhost/{id}")
    }
}

const MAX_CONCURRENT_CLOUD_FETCHES: usize = 4;
const CACHE_CONTROL_IMMUTABLE: &str = "public, max-age=86400";
const CACHE_CONTROL_NO_STORE: &str = "no-store";

static CLOUD_FETCH_GATE: OnceLock<(Mutex<usize>, Condvar)> = OnceLock::new();

struct CloudFetchGuard {
    gate: &'static (Mutex<usize>, Condvar),
}

impl CloudFetchGuard {
    fn acquire() -> Self {
        let gate = CLOUD_FETCH_GATE.get_or_init(|| (Mutex::new(0), Condvar::new()));
        let (lock, cvar) = gate;
        if let Ok(mut active) = lock.lock() {
            while *active >= MAX_CONCURRENT_CLOUD_FETCHES {
                match cvar.wait(active) {
                    Ok(guard) => active = guard,
                    Err(_) => return Self { gate },
                }
            }
            *active += 1;
        }
        Self { gate }
    }
}

impl Drop for CloudFetchGuard {
    fn drop(&mut self) {
        let (lock, cvar) = self.gate;
        if let Ok(mut active) = lock.lock() {
            *active = active.saturating_sub(1);
            cvar.notify_one();
        }
    }
}

const GIF_LIMIT: usize = 32 * 1024 * 1024;

fn read_local_gif(path: &Path) -> Option<Vec<u8>> {
    if !path.extension()?.eq_ignore_ascii_case("gif") {
        return None;
    }
    if platform::is_cloud_placeholder(path) {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > GIF_LIMIT as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take(GIF_LIMIT as u64 + 1).read_to_end(&mut data).ok()?;
    (data.len() <= GIF_LIMIT && matches!(data.get(..6), Some(b"GIF87a" | b"GIF89a")))
        .then_some(data)
}

fn gif_preview(source: &str, id: &str, network: bool) -> Option<Vec<u8>> {
    match source {
        "local" => read_local_gif(Path::new(id)),
        "photokit" => {
            let _guard = network.then(CloudFetchGuard::acquire);
            swift_bridge::fetch_photokit_gif(id, network, GIF_LIMIT)
                .map_err(|code| tracing::debug!(code, network, "GIF preview unavailable"))
                .ok()
        }
        _ => None,
    }
}

/// Tauri 2.0 异步自定义缩略图协议：`thumb://localhost/{asset_id}`（支持 `?size=hd` 按需 1024px 高清预览）
/// 严禁通过 invoke 传输 Base64；独立线程池按需读取缓存或调用 Swift ImageIO/PhotoKit 硬件生成。
pub fn handle_thumb_protocol<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    let uri_path = request.uri().path().trim_start_matches('/').to_string();
    let query = request.uri().query().unwrap_or("");
    let has = |key| query.split('&').any(|kv| kv == key);
    let studio = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("studio="))
        .map(str::to_owned);
    let is_hd = has("size=hd");
    let strict = has("preview=1");
    let local_base = strict && !is_hd && !query.split('&').any(|kv| kv.starts_with("retry="));
    let cloud_gif = has("gif=icloud");
    let gif = cloud_gif || has("gif=local");

    tauri::async_runtime::spawn_blocking(move || {
        let Ok(asset_id) = uri_path.split('?').next().unwrap_or("").parse::<i64>() else {
            responder.respond(build_error_response(StatusCode::BAD_REQUEST, "invalid asset id"));
            return;
        };

        let state = app.state::<AppState>();
        let Ok(_guard) = state.begin_task() else {
            responder.respond(build_error_response(StatusCode::SERVICE_UNAVAILABLE, "storage busy"));
            return;
        };
        if let Some(key) = studio {
            let data = crate::commands::studio::read_preview(&state, asset_id, &key);
            responder.respond(match data {
                Some(bytes) => build_image_response("image/png", bytes, CACHE_CONTROL_NO_STORE),
                None => build_error_response(StatusCode::NOT_FOUND, "preview unavailable"),
            });
            return;
        }
        // 动图只响应当前预览的独立请求，绝不读写 JPEG 缓存。
        if gif {
            let bytes = match state.db.get_asset_source_info(asset_id) {
                Ok(Some((source, id, media, _, _))) if media == "image" => {
                    gif_preview(&source, &id, cloud_gif && !offline())
                }
                _ => None,
            };
            responder.respond(match bytes {
                Some(data) => build_image_response("image/gif", data, CACHE_CONTROL_NO_STORE),
                None => build_error_response(StatusCode::NOT_FOUND, "GIF unavailable"),
            });
            return;
        }
        let cache_file = if is_hd {
            state.thumb_hd_cache_path(asset_id)
        } else {
            state.thumb_cache_path(asset_id)
        };
        let max_pixel_size = if is_hd { 1024 } else { 384 };

        // 1. 优先命中本地磁盘对应规格缓存，并对疑似早期误存的极小糊图做自愈淘汰
        let mut cached_source_info: Option<(String, String, String, bool, u32)> = None;
        let mut stale_fallback: Option<Vec<u8>> = None;
        if let Ok(bytes) = std::fs::read(&cache_file) {
            let passes_fast_check = cached_jpeg_max_side(&bytes)
                .is_some_and(|side| side >= min_acceptable_side(max_pixel_size, 0));
            if passes_fast_check {
                responder.respond(build_image_response("image/jpeg", bytes, CACHE_CONTROL_IMMUTABLE));
                return;
            }
            if let Ok(Some(info)) = state.db.get_asset_source_info(asset_id) {
                let asset_max_side = info.4;
                if !is_thumb_undersized(&bytes, max_pixel_size, asset_max_side) {
                    responder.respond(build_image_response("image/jpeg", bytes, CACHE_CONTROL_IMMUTABLE));
                    return;
                }
                tracing::info!(
                    asset_id,
                    max_pixel_size,
                    asset_max_side,
                    "evicting undersized stale thumbnail cache"
                );
                let _ = std::fs::remove_file(&cache_file);
                stale_fallback = Some(bytes);
                cached_source_info = Some(info);
            } else {
                responder.respond(build_image_response("image/jpeg", bytes, CACHE_CONTROL_IMMUTABLE));
                return;
            }
        }

        // 2. 缓存未命中或已被淘汰：查数据库并按数据源按需生成 384px / 1024px 高质量预览
        let Some((source_type, external_id, media_type, _is_cloud, asset_max_side)) =
            cached_source_info.or_else(|| state.db.get_asset_source_info(asset_id).ok().flatten())
        else {
            responder.respond(build_error_response(StatusCode::NOT_FOUND, "asset not found"));
            return;
        };

        // 首次基础图只读缓存或本地代理，不和高清请求同时下载两份云端预览。
        if local_base && source_type == "photokit" {
            let response = match swift_bridge::fetch_photokit_thumbnail(&external_id, 384, false) {
                Ok(bytes) => build_image_response("image/jpeg", bytes, CACHE_CONTROL_NO_STORE),
                Err(_) => match stale_fallback {
                    Some(bytes) => build_image_response("image/jpeg", bytes, CACHE_CONTROL_NO_STORE),
                    None => build_error_response(StatusCode::NOT_FOUND, "local preview unavailable"),
                },
            };
            responder.respond(response);
            return;
        }

        if let Some(jpeg_bytes) = generate_and_cache_thumbnail_checked(
            &source_type,
            &external_id,
            &media_type,
            max_pixel_size,
            asset_max_side,
            &cache_file,
            true,
        ) {
            // 先将图像字节返回给 WebView，再在后台线程执行缓存调度与高清目录淘汰，避免阻塞灯箱出图。
            responder.respond(build_image_response("image/jpeg", jpeg_bytes, CACHE_CONTROL_IMMUTABLE));
            crate::commands::storage::schedule(&state, false);
            if is_hd {
                prune_hd_cache_if_needed(&state.thumb_cache_dir.join("hd"), 400);
            }
            return;
        }

        // 分层预览由前端独立显示基础图，不能把占位图或低清图误报为高清成功。
        if strict {
            tracing::warn!(asset_id, max_pixel_size, "preview unavailable");
            responder.respond(build_error_response(StatusCode::NOT_FOUND, "preview unavailable"));
            return;
        }

        // 2.5 高清预览超时或失败时：立即返回本地 384px 基础缓存 / 零流量本地微缩图（不写 hd 缓存），防止卡片长时间黑屏
        if is_hd {
            let base_cache = state.thumb_cache_path(asset_id);
            let temp_bytes = std::fs::read(&base_cache).ok().or_else(|| {
                if source_type == "photokit" {
                    swift_bridge::fetch_photokit_thumbnail(&external_id, 384, false).ok()
                } else {
                    None
                }
            });
            if let Some(bytes) = temp_bytes.or(stale_fallback) {
                responder.respond(build_image_response("image/jpeg", bytes, CACHE_CONTROL_NO_STORE));
                return;
            }
        } else if let Some(bytes) = stale_fallback {
            responder.respond(build_image_response("image/jpeg", bytes, CACHE_CONTROL_NO_STORE));
            return;
        }

        // 3. 视频或无法解码文件回退轻量占位图，避免 UI 破图
        let svg = placeholder_svg(media_type == "video");
        responder.respond(build_image_response(
            "image/svg+xml",
            svg.into_bytes(),
            CACHE_CONTROL_NO_STORE,
        ));
    });
}

/// 供流水线 Stage 2 复用的 384px 缩略图解码与落盘缓存逻辑。
pub fn generate_and_cache_thumbnail(
    source_type: &str,
    external_id: &str,
    media_type: &str,
    cache_file: &Path,
) -> Option<Vec<u8>> {
    generate_and_cache_thumbnail_with_size(source_type, external_id, media_type, 384, cache_file)
}

/// 供后台 AI 批量分析阶段（Stage 3 Vision / SigLIP 2 / Stage 5）复用：
/// 仅读取磁盘缓存、本地文件解码或零流量 PhotoKit 本地代理，绝不因弱网触发 8 秒 iCloud 超时阻塞。
pub fn generate_and_cache_local_thumbnail(
    source_type: &str,
    external_id: &str,
    media_type: &str,
    cache_file: &Path,
) -> Option<Vec<u8>> {
    generate_and_cache_thumbnail_checked(
        source_type,
        external_id,
        media_type,
        384,
        0,
        cache_file,
        false,
    )
}

/// 支持自定义像素上限的缩略图/预览图解码与落盘缓存逻辑。
pub fn generate_and_cache_thumbnail_with_size(
    source_type: &str,
    external_id: &str,
    media_type: &str,
    max_pixel_size: u32,
    cache_file: &Path,
) -> Option<Vec<u8>> {
    generate_and_cache_thumbnail_checked(
        source_type,
        external_id,
        media_type,
        max_pixel_size,
        0,
        cache_file,
        true,
    )
}

fn generate_and_cache_thumbnail_checked(
    source_type: &str,
    external_id: &str,
    media_type: &str,
    max_pixel_size: u32,
    asset_max_side: u32,
    cache_file: &Path,
    allow_cloud: bool,
) -> Option<Vec<u8>> {
    if let Ok(existing) = std::fs::read(cache_file) {
        if !is_thumb_undersized(&existing, max_pixel_size, asset_max_side) {
            return Some(existing);
        }
        let _ = std::fs::remove_file(cache_file);
    }

    let bytes = if source_type == "photokit" {
        // 两阶段拉取：阶段 1 严格 0 流量本地 proxy；仅 allow_cloud=true 且非离线时受 4 路并发门控限制拉取轻量预览
        match swift_bridge::fetch_photokit_thumbnail(external_id, max_pixel_size, false) {
            Ok(b) => Some(b),
            Err(-20) if allow_cloud && !offline() => {
                let _guard = CloudFetchGuard::acquire();
                swift_bridge::fetch_photokit_thumbnail(external_id, max_pixel_size, true).ok()
            }
            Err(_) => None,
        }
    } else {
        if media_type == "video" {
            // 本地视频使用平台原生引擎（macOS AVFoundation / Windows Shell）截取单帧封面
            platform::decode_video_thumbnail(external_id, max_pixel_size)
                .ok()
                .or_else(|| platform::decode_local_thumbnail(external_id, max_pixel_size).ok())
        } else {
            let path = Path::new(external_id);
            platform::decode_local_thumbnail(external_id, max_pixel_size)
                .ok()
                .or_else(|| {
                    (!platform::is_cloud_placeholder(path))
                        .then(|| platform::decode_thumbnail_rust_oriented(path, max_pixel_size).ok())
                        .flatten()
                })
        }
    }?;

    if is_thumb_undersized(&bytes, max_pixel_size, asset_max_side) {
        return None;
    }

    write_cache_atomic(cache_file, &bytes);
    Some(bytes)
}

fn cached_jpeg_max_side(bytes: &[u8]) -> Option<u32> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    Some(w.max(h))
}

pub(crate) fn min_acceptable_side(max_pixel_size: u32, asset_max_side: u32) -> u32 {
    let expected = if asset_max_side > 0 {
        max_pixel_size.min(asset_max_side)
    } else {
        max_pixel_size
    };
    let ratio = if max_pixel_size >= 768 { 70 } else { 68 };
    (expected * ratio) / 100
}

pub(crate) fn is_thumb_undersized(bytes: &[u8], max_pixel_size: u32, asset_max_side: u32) -> bool {
    let Some(actual_max_side) = cached_jpeg_max_side(bytes) else {
        return false;
    };
    actual_max_side < min_acceptable_side(max_pixel_size, asset_max_side)
}

/// 同目录临时文件原子写入缩略图缓存，避免后台流水线与前端并发读写造成半截损坏 JPEG。
fn write_cache_atomic(cache_file: &Path, bytes: &[u8]) {
    use std::io::Write;
    let Some(parent) = cache_file.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    if let Ok(mut tmp) = tempfile::Builder::new()
        .prefix(".thumb-")
        .suffix(".tmp")
        .tempfile_in(parent)
    {
        if tmp.write_all(bytes).is_ok() {
            let _ = tmp.persist(cache_file);
        }
    }
}

pub fn thumb_cache_file(cache_dir: &Path, asset_id: i64) -> PathBuf {
    cache_dir.join(format!("{asset_id}.jpg"))
}

pub fn thumb_hd_cache_file(cache_dir: &Path, asset_id: i64) -> PathBuf {
    cache_dir.join("hd").join(format!("{asset_id}.jpg"))
}

/// 限制高清按需预览磁盘缓存上限（超过 max_files 时淘汰最旧文件至 80%），防止占用过多空间。
fn prune_hd_cache_if_needed(hd_dir: &Path, max_files: usize) {
    let Ok(entries) = std::fs::read_dir(hd_dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((modified, e.path()))
        })
        .collect();

    if files.len() <= max_files {
        return;
    }
    files.sort_by_key(|(mtime, _)| *mtime);
    let keep_target = (max_files * 4) / 5;
    let remove_count = files.len().saturating_sub(keep_target);
    for (_, path) in files.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

fn build_image_response(content_type: &str, body: Vec<u8>, cache_control: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn build_error_response(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, CACHE_CONTROL_NO_STORE)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_gif_keeps_frames_and_rejects_wrong_format() {
        let path = std::env::temp_dir().join(format!("kurobox-{}.GIF", std::process::id()));
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for color in [0, 255] {
                encoder.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                    2, 2, image::Rgba([color, 0, 0, 255]),
                ))).unwrap();
            }
        }
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(read_local_gif(&path).unwrap(), bytes);
        std::fs::write(&path, b"not a gif").unwrap();
        assert!(read_local_gif(&path).is_none());
        std::fs::remove_file(path).unwrap();
    }

    fn make_test_jpeg(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([120, 140, 160]));
        let mut cursor = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();
        cursor.into_inner()
    }

    #[test]
    fn undersized_thumbnail_detection_catches_stale_micro_thumbs() {
        let tiny_180 = make_test_jpeg(180, 120);
        let small_360 = make_test_jpeg(360, 240);
        let crisp_1024 = make_test_jpeg(1024, 682);
        let genuine_small_200 = make_test_jpeg(200, 200);

        assert!(is_thumb_undersized(&tiny_180, 384, 1616));
        assert!(is_thumb_undersized(&small_360, 1024, 3207));
        assert!(!is_thumb_undersized(&crisp_1024, 1024, 3207));
        assert!(!is_thumb_undersized(&genuine_small_200, 1024, 200));
    }

    #[test]
    fn local_thumbnail_helper_caches_local_image() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source.jpg");
        let cache = dir.path().join("thumbs").join("1.jpg");
        let img = image::RgbImage::from_pixel(640, 480, image::Rgb([90, 120, 150]));
        img.save(&src).unwrap();

        let bytes = generate_and_cache_local_thumbnail(
            "local",
            src.to_str().unwrap(),
            "image",
            &cache,
        )
        .expect("should generate local thumbnail");
        assert!(!bytes.is_empty());
        assert!(cache.is_file());
        assert_eq!(std::fs::read(&cache).unwrap(), bytes);
    }
}
