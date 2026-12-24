use crate::ffi::swift_bridge::{self, BridgeCapabilities, FaceAnalysis, MediaMetadata, VisionAnalysis};
use std::process::Command;

pub fn read_media_metadata(file_path: &str, is_video: bool) -> Result<MediaMetadata, String> {
    swift_bridge::read_media_metadata(file_path, is_video)
}

pub fn decode_local_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let path = std::path::Path::new(file_path);
    if crate::platform::raw_preview::is_raw_path(path) {
        if let Ok(bytes) = crate::platform::raw_preview::extract_raw_preview_jpeg(path, max_pixel_size) {
            return Ok(bytes);
        }
    }
    swift_bridge::decode_local_thumbnail(file_path, max_pixel_size)
}

pub fn decode_video_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    swift_bridge::decode_video_thumbnail(file_path, max_pixel_size)
}

pub fn analyze_image_vision(
    image_bytes: &[u8],
    run_ocr: bool,
    tags_only: bool,
    classify: bool,
) -> Result<VisionAnalysis, String> {
    swift_bridge::analyze_image_vision(image_bytes, run_ocr, tags_only, classify)
}

pub fn score_image_aesthetics(image_bytes: &[u8]) -> Result<(f32, bool), String> {
    swift_bridge::score_image_aesthetics(image_bytes)
}

pub fn analyze_faces(image_bytes: &[u8]) -> Result<FaceAnalysis, String> {
    swift_bridge::analyze_faces(image_bytes)
}

pub fn recognize_text_only(image_bytes: &[u8]) -> Result<Option<String>, String> {
    swift_bridge::recognize_text_only(image_bytes)
}

pub fn set_app_icon_svg(svg_bytes: &[u8]) -> Result<(), String> {
    swift_bridge::set_app_icon_svg(svg_bytes)
}

pub fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    let status = Command::new("open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(|e| format!("无法打开访达: {e}"))?;
    if !status.success() {
        return Err("访达高亮文件失败".into());
    }
    Ok(())
}

pub fn get_bridge_capabilities() -> BridgeCapabilities {
    swift_bridge::get_bridge_capabilities().unwrap_or(BridgeCapabilities {
        bridge_version: "unavailable".into(),
        os_version: std::env::consts::OS.into(),
        supports_aesthetics_v15: false,
        supports_foundation_models: false,
        photo_kit_auth_status: -1,
    })
}
