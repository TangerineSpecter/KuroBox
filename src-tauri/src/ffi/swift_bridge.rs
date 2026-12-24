use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
#[cfg(target_os = "macos")]
use std::ptr;

#[repr(C)]
pub struct VisionAnalysisResultRaw {
    pub aesthetic_score: f32,
    pub is_utility: bool,
    pub has_barcode: bool,
    pub feature_vec_ptr: *mut f32,
    pub feature_vec_len: usize,
    pub labels_json_ptr: *mut c_char,
    pub ocr_text_ptr: *mut c_char,
    pub status_code: i32,
}

#[repr(C)]
pub struct FaceAnalysisResultRaw {
    pub face_quality: f32,
    pub has_face: bool,
    pub has_closed_eye: bool,
    pub has_smile: bool,
    pub status_code: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCapabilities {
    pub bridge_version: String,
    pub os_version: String,
    pub supports_aesthetics_v15: bool,
    pub supports_foundation_models: bool,
    pub photo_kit_auth_status: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionLabel {
    pub identifier: String,
    pub confidence: f32,
}

#[derive(Debug, Clone)]
pub struct VisionAnalysis {
    pub aesthetic_score: f32,
    pub is_utility: bool,
    pub has_barcode: bool,
    pub feature_vec: Vec<f32>,
    pub labels: Vec<VisionLabel>,
    pub ocr_text: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct FaceAnalysis {
    pub face_quality: f32,
    pub has_face: bool,
    pub has_closed_eye: bool,
    pub has_smile: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaMetadata {
    pub width: i32,
    pub height: i32,
    pub duration: f64,
    pub taken_at: i64,
    pub has_camera_exif: bool,
    pub make: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoKitAlbumDto {
    pub local_id: String,
    pub title: String,
    pub asset_count: usize,
    pub can_delete: bool,
    #[serde(default, skip_serializing)]
    pub cover_ids: Vec<String>,
    #[serde(skip_deserializing)]
    pub cover_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoKitAssetRecord {
    pub local_id: String,
    pub media_type: String,
    pub is_cloud_only: bool,
    pub file_size: i64,
    pub duration: f64,
    pub taken_at: i64,
    pub mtime: i64,
    pub width: i32,
    pub height: i32,
    pub media_subtypes: u32,
    pub content_id: Option<String>,
    pub filename: String,
    #[serde(default)]
    pub resource_skipped: bool,
}

#[cfg(target_os = "macos")]
extern "C" {
    fn mac_bridge_version(out_json_ptr: *mut *mut c_char) -> i32;

    fn mac_read_media_metadata(
        file_path: *const c_char,
        is_video: bool,
        out_json_ptr: *mut *mut c_char,
    ) -> i32;

    fn mac_decode_thumbnail(
        file_path: *const c_char,
        max_pixel_size: u32,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_decode_video_thumbnail(
        file_path: *const c_char,
        max_pixel_size: u32,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_photokit_auth_status() -> i32;

    fn mac_request_photokit_auth() -> i32;

    fn mac_enumerate_photokit_assets(
        limit: u32,
        known_mtimes_json: *const c_char,
        out_json_ptr: *mut *mut c_char,
    ) -> i32;

    fn mac_enumerate_photokit_albums(out_json_ptr: *mut *mut c_char) -> i32;

    fn mac_enumerate_photokit_album_asset_ids(
        album_local_id: *const c_char,
        out_json_ptr: *mut *mut c_char,
    ) -> i32;

    fn mac_fetch_photokit_thumbnail(
        local_id: *const c_char,
        max_pixel_size: u32,
        allow_network: bool,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_fetch_photokit_gif(
        local_id: *const c_char,
        allow_network: bool,
        byte_limit: usize,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_delete_photokit_album(json: *const c_char) -> i32;
    fn mac_delete_photokit_assets(local_ids_json: *const c_char) -> i32;

    fn mac_analyze_image_vision(
        image_bytes: *const u8,
        image_len: usize,
        run_ocr: bool,
        tags_only: bool,
        classify: bool,
        out_result: *mut VisionAnalysisResultRaw,
    ) -> i32;

    fn mac_score_image_aesthetics(
        image_bytes: *const u8,
        image_len: usize,
        out_score: *mut f32,
        out_is_utility: *mut bool,
    ) -> i32;

    fn mac_recognize_text_only(
        image_bytes: *const u8,
        image_len: usize,
        out_text_ptr: *mut *mut c_char,
    ) -> i32;

    fn mac_analyze_faces(
        image_bytes: *const u8,
        image_len: usize,
        out_result: *mut FaceAnalysisResultRaw,
    ) -> i32;

    fn mac_foundation_review_utility(
        context_json: *const c_char,
        out_summary_ptr: *mut *mut c_char,
    ) -> i32;

    fn mac_set_app_icon_svg(bytes: *const u8, len: usize) -> i32;

    fn mac_free_bytes(ptr: *mut u8, len: usize);
    fn mac_free_c_string(ptr: *mut c_char);
    fn mac_free_vision_result(result: *mut VisionAnalysisResultRaw);
}

#[cfg(target_os = "macos")]
pub fn get_bridge_capabilities() -> Result<BridgeCapabilities, String> {
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_bridge_version(&mut ptr_out) };
    if rc != 0 || ptr_out.is_null() {
        return Err(format!("mac_bridge_version failed with code {rc}"));
    }
    let json = unsafe {
        let s = CStr::from_ptr(ptr_out).to_string_lossy().into_owned();
        mac_free_c_string(ptr_out);
        s
    };
    serde_json::from_str(&json).map_err(|e| format!("failed to parse bridge capabilities: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn get_bridge_capabilities() -> Result<BridgeCapabilities, String> {
    Ok(BridgeCapabilities {
        bridge_version: "stub".into(),
        os_version: std::env::consts::OS.into(),
        supports_aesthetics_v15: false,
        supports_foundation_models: false,
        photo_kit_auth_status: -1,
    })
}

#[cfg(target_os = "macos")]
pub fn read_media_metadata(file_path: &str, is_video: bool) -> Result<MediaMetadata, String> {
    let c_path = CString::new(file_path).map_err(|e| format!("invalid path: {e}"))?;
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_read_media_metadata(c_path.as_ptr(), is_video, &mut ptr_out) };
    if rc != 0 || ptr_out.is_null() {
        return Err(format!("mac_read_media_metadata failed with code {rc}"));
    }
    let json = unsafe {
        let s = CStr::from_ptr(ptr_out).to_string_lossy().into_owned();
        mac_free_c_string(ptr_out);
        s
    };
    serde_json::from_str(&json).map_err(|e| format!("failed to parse media metadata: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn read_media_metadata(_file_path: &str, _is_video: bool) -> Result<MediaMetadata, String> {
    Ok(MediaMetadata::default())
}

#[cfg(target_os = "macos")]
pub fn decode_local_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let c_path = CString::new(file_path).map_err(|e| format!("invalid path: {e}"))?;
    let mut out_buf: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;

    let rc = unsafe { mac_decode_thumbnail(c_path.as_ptr(), max_pixel_size, &mut out_buf, &mut out_len) };
    if rc != 0 || out_buf.is_null() || out_len == 0 {
        return Err(format!("mac_decode_thumbnail failed with code {rc}"));
    }

    let bytes = unsafe {
        let slice = std::slice::from_raw_parts(out_buf, out_len);
        let vec = slice.to_vec();
        mac_free_bytes(out_buf, out_len);
        vec
    };
    Ok(bytes)
}

#[cfg(not(target_os = "macos"))]
pub fn decode_local_thumbnail(_file_path: &str, _max_pixel_size: u32) -> Result<Vec<u8>, String> {
    Err("Swift ImageIO bridge is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn decode_video_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let c_path = CString::new(file_path).map_err(|e| format!("invalid path: {e}"))?;
    let mut out_buf: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;

    let rc = unsafe {
        mac_decode_video_thumbnail(c_path.as_ptr(), max_pixel_size, &mut out_buf, &mut out_len)
    };
    if rc != 0 || out_buf.is_null() || out_len == 0 {
        return Err(format!("mac_decode_video_thumbnail failed with code {rc}"));
    }

    let bytes = unsafe {
        let slice = std::slice::from_raw_parts(out_buf, out_len);
        let vec = slice.to_vec();
        mac_free_bytes(out_buf, out_len);
        vec
    };
    Ok(bytes)
}

#[cfg(not(target_os = "macos"))]
pub fn decode_video_thumbnail(_file_path: &str, _max_pixel_size: u32) -> Result<Vec<u8>, String> {
    Err("Swift AVFoundation bridge is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn photokit_auth_status() -> i32 {
    unsafe { mac_photokit_auth_status() }
}

#[cfg(not(target_os = "macos"))]
pub fn photokit_auth_status() -> i32 {
    -1
}

#[cfg(target_os = "macos")]
pub fn request_photokit_auth() -> i32 {
    unsafe { mac_request_photokit_auth() }
}

#[cfg(not(target_os = "macos"))]
pub fn request_photokit_auth() -> i32 {
    -1
}

#[cfg(target_os = "macos")]
pub fn enumerate_photokit_albums() -> Result<Vec<PhotoKitAlbumDto>, String> {
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_enumerate_photokit_albums(&mut ptr_out) };
    if rc == -10 {
        return Ok(Vec::new());
    }
    if rc != 0 || ptr_out.is_null() {
        return Err(format!("mac_enumerate_photokit_albums failed with code {rc}"));
    }
    let json = unsafe {
        let s = CStr::from_ptr(ptr_out).to_string_lossy().into_owned();
        mac_free_c_string(ptr_out);
        s
    };
    serde_json::from_str(&json).map_err(|e| format!("failed to parse PhotoKit albums JSON: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn enumerate_photokit_albums() -> Result<Vec<PhotoKitAlbumDto>, String> {
    Ok(Vec::new())
}

#[cfg(target_os = "macos")]
pub fn enumerate_photokit_album_asset_ids(album_local_id: &str) -> Result<Vec<String>, String> {
    let c_id = CString::new(album_local_id).map_err(|e| format!("invalid album id: {e}"))?;
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_enumerate_photokit_album_asset_ids(c_id.as_ptr(), &mut ptr_out) };
    if rc == -10 {
        return Err("尚未获得系统“照片”访问权限，请在系统设置中授权后重试".into());
    }
    if rc != 0 || ptr_out.is_null() {
        return Err(format!("mac_enumerate_photokit_album_asset_ids failed with code {rc}"));
    }
    let json = unsafe {
        let s = CStr::from_ptr(ptr_out).to_string_lossy().into_owned();
        mac_free_c_string(ptr_out);
        s
    };
    serde_json::from_str(&json).map_err(|e| format!("failed to parse PhotoKit album asset IDs: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn enumerate_photokit_album_asset_ids(_album_local_id: &str) -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

#[cfg(target_os = "macos")]
pub fn enumerate_photokit_assets(
    limit: u32,
    known_mtimes: &std::collections::HashMap<&str, i64>,
) -> Result<Vec<PhotoKitAssetRecord>, String> {
    let known_c_str = if known_mtimes.is_empty() {
        None
    } else {
        let json = serde_json::to_string(known_mtimes)
            .map_err(|e| format!("failed to encode known PhotoKit mtimes: {e}"))?;
        Some(CString::new(json).map_err(|e| format!("invalid known mtimes JSON: {e}"))?)
    };
    let known_ptr = known_c_str.as_ref().map_or(ptr::null(), |c| c.as_ptr());
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_enumerate_photokit_assets(limit, known_ptr, &mut ptr_out) };
    if rc == -10 {
        return Err("尚未获得系统“照片”访问权限，请在系统设置中授权后重试".into());
    }
    if rc != 0 || ptr_out.is_null() {
        return Err(format!("mac_enumerate_photokit_assets failed with code {rc}"));
    }
    let json = unsafe {
        let s = CStr::from_ptr(ptr_out).to_string_lossy().into_owned();
        mac_free_c_string(ptr_out);
        s
    };
    serde_json::from_str(&json).map_err(|e| format!("failed to parse PhotoKit assets JSON: {e}"))
}

#[cfg(not(target_os = "macos"))]
pub fn enumerate_photokit_assets(
    _limit: u32,
    _known_mtimes: &std::collections::HashMap<&str, i64>,
) -> Result<Vec<PhotoKitAssetRecord>, String> {
    Err("PhotoKit is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn fetch_photokit_thumbnail(
    local_id: &str,
    max_pixel_size: u32,
    allow_network: bool,
) -> Result<Vec<u8>, i32> {
    let c_id = CString::new(local_id).map_err(|_| -1)?;
    let mut out_buf: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;

    let rc = unsafe {
        mac_fetch_photokit_thumbnail(
            c_id.as_ptr(),
            max_pixel_size,
            allow_network,
            &mut out_buf,
            &mut out_len,
        )
    };
    if rc != 0 || out_buf.is_null() || out_len == 0 {
        return Err(rc);
    }

    let bytes = unsafe {
        let slice = std::slice::from_raw_parts(out_buf, out_len);
        let vec = slice.to_vec();
        mac_free_bytes(out_buf, out_len);
        vec
    };
    Ok(bytes)
}

#[cfg(not(target_os = "macos"))]
pub fn fetch_photokit_thumbnail(
    _local_id: &str,
    _max_pixel_size: u32,
    _allow_network: bool,
) -> Result<Vec<u8>, i32> {
    Err(-1)
}

#[cfg(target_os = "macos")]
pub fn fetch_photokit_gif(local_id: &str, network: bool, limit: usize) -> Result<Vec<u8>, i32> {
    let id = CString::new(local_id).map_err(|_| -1)?;
    let mut buf = ptr::null_mut();
    let mut len = 0;
    unsafe {
        let rc = mac_fetch_photokit_gif(id.as_ptr(), network, limit, &mut buf, &mut len);
        if rc != 0 || buf.is_null() || len == 0 {
            return Err(rc);
        }
        let bytes = std::slice::from_raw_parts(buf, len).to_vec();
        mac_free_bytes(buf, len);
        Ok(bytes)
    }
}

#[cfg(not(target_os = "macos"))]
pub fn fetch_photokit_gif(_: &str, _: bool, _: usize) -> Result<Vec<u8>, i32> {
    Err(-1)
}

#[cfg(target_os = "macos")]
pub fn delete_photokit_assets(local_ids: &[String]) -> Result<(), String> {
    let json = serde_json::to_string(local_ids).map_err(|e| e.to_string())?;
    let c_json = CString::new(json).map_err(|e| e.to_string())?;
    let rc = unsafe { mac_delete_photokit_assets(c_json.as_ptr()) };
    if rc == 0 {
        Ok(())
    } else if rc == -11 {
        Err("USER_CANCELLED".into())
    } else if rc == -10 {
        Err("无系统“照片”删除权限".into())
    } else {
        Err(format!("mac_delete_photokit_assets failed with code {rc}"))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn delete_photokit_assets(_local_ids: &[String]) -> Result<(), String> {
    Err("PhotoKit delete is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn analyze_image_vision(image_bytes: &[u8], run_ocr: bool, tags_only: bool, classify: bool) -> Result<VisionAnalysis, String> {
    let mut raw = VisionAnalysisResultRaw {
        aesthetic_score: 0.0,
        is_utility: false,
        has_barcode: false,
        feature_vec_ptr: ptr::null_mut(),
        feature_vec_len: 0,
        labels_json_ptr: ptr::null_mut(),
        ocr_text_ptr: ptr::null_mut(),
        status_code: 0,
    };

    let rc = unsafe {
        mac_analyze_image_vision(image_bytes.as_ptr(), image_bytes.len(), run_ocr, tags_only, classify, &mut raw)
    };
    if rc != 0 {
        unsafe { mac_free_vision_result(&mut raw) };
        return Err(format!("mac_analyze_image_vision failed with code {rc}"));
    }

    let feature_vec = if !raw.feature_vec_ptr.is_null() && raw.feature_vec_len > 0 {
        unsafe { std::slice::from_raw_parts(raw.feature_vec_ptr, raw.feature_vec_len).to_vec() }
    } else {
        Vec::new()
    };

    let labels: Vec<VisionLabel> = if !raw.labels_json_ptr.is_null() {
        let s = unsafe { CStr::from_ptr(raw.labels_json_ptr).to_string_lossy() };
        serde_json::from_str(&s).unwrap_or_default()
    } else {
        Vec::new()
    };

    let ocr_text = if !raw.ocr_text_ptr.is_null() {
        let s = unsafe { CStr::from_ptr(raw.ocr_text_ptr).to_string_lossy().into_owned() };
        if s.is_empty() { None } else { Some(s) }
    } else {
        None
    };

    let result = VisionAnalysis {
        aesthetic_score: raw.aesthetic_score,
        is_utility: raw.is_utility,
        has_barcode: raw.has_barcode,
        feature_vec,
        labels,
        ocr_text,
    };

    unsafe { mac_free_vision_result(&mut raw) };
    Ok(result)
}

#[cfg(not(target_os = "macos"))]
pub fn analyze_image_vision(_image_bytes: &[u8], _run_ocr: bool, _tags_only: bool, _classify: bool) -> Result<VisionAnalysis, String> {
    Err("Vision bridge is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn score_image_aesthetics(image_bytes: &[u8]) -> Result<(f32, bool), String> {
    let mut score: f32 = 0.0;
    let mut is_utility = false;
    let rc = unsafe {
        mac_score_image_aesthetics(
            image_bytes.as_ptr(),
            image_bytes.len(),
            &mut score,
            &mut is_utility,
        )
    };
    if rc == 0 {
        Ok((score, is_utility))
    } else if rc == -10 {
        Err("Apple Vision 美学评分需要 macOS 15+".into())
    } else {
        Err(format!("mac_score_image_aesthetics failed with code {rc}"))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn score_image_aesthetics(_image_bytes: &[u8]) -> Result<(f32, bool), String> {
    Err("Vision aesthetics bridge is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn analyze_faces(image_bytes: &[u8]) -> Result<FaceAnalysis, String> {
    let mut raw = FaceAnalysisResultRaw {
        face_quality: 0.0,
        has_face: false,
        has_closed_eye: false,
        has_smile: false,
        status_code: 0,
    };

    let rc = unsafe { mac_analyze_faces(image_bytes.as_ptr(), image_bytes.len(), &mut raw) };
    if rc != 0 {
        return Err(format!("mac_analyze_faces failed with code {rc}"));
    }

    Ok(FaceAnalysis {
        face_quality: raw.face_quality,
        has_face: raw.has_face,
        has_closed_eye: raw.has_closed_eye,
        has_smile: raw.has_smile,
    })
}

#[cfg(not(target_os = "macos"))]
pub fn analyze_faces(_image_bytes: &[u8]) -> Result<FaceAnalysis, String> {
    Ok(FaceAnalysis::default())
}

#[cfg(target_os = "macos")]
pub fn recognize_text_only(image_bytes: &[u8]) -> Result<Option<String>, String> {
    let mut out_ptr: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_recognize_text_only(image_bytes.as_ptr(), image_bytes.len(), &mut out_ptr) };
    if rc != 0 {
        return Err(format!("mac_recognize_text_only failed with code {rc}"));
    }
    if out_ptr.is_null() {
        return Ok(None);
    }
    let text = unsafe {
        let s = CStr::from_ptr(out_ptr).to_string_lossy().into_owned();
        mac_free_c_string(out_ptr);
        s
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn recognize_text_only(_image_bytes: &[u8]) -> Result<Option<String>, String> {
    Err("Vision OCR bridge is only available on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn foundation_review_utility(context_json: &str) -> Result<String, String> {
    let c_ctx = CString::new(context_json).map_err(|e| e.to_string())?;
    let mut out_ptr: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_foundation_review_utility(c_ctx.as_ptr(), &mut out_ptr) };
    if rc != 0 || out_ptr.is_null() {
        return Err(format!("mac_foundation_review_utility failed with code {rc}"));
    }
    let summary = unsafe {
        let s = CStr::from_ptr(out_ptr).to_string_lossy().into_owned();
        mac_free_c_string(out_ptr);
        s
    };
    Ok(summary)
}

#[cfg(not(target_os = "macos"))]
pub fn foundation_review_utility(_context_json: &str) -> Result<String, String> {
    Ok("当前非 macOS 环境，已降级为本地规则判定".into())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn swift_bridge_ffi_roundtrip_works() {
        let caps = get_bridge_capabilities().expect("mac_bridge_version should succeed");
        assert_eq!(caps.bridge_version, "1.0.0");
        assert!(!caps.os_version.is_empty());
        assert!(caps.supports_aesthetics_v15);

        let review = foundation_review_utility(r#"{"hasBarcode":true}"#)
            .expect("mac_foundation_review_utility should succeed");
        assert!(review.contains("二维码"));
    }

    #[test]
    fn imageio_metadata_and_thumbnail_work_on_real_image() {
        let tmp_dir = std::env::temp_dir().join("kurobox_swift_test");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let img_path = tmp_dir.join("sample_test.png");

        let img = image::RgbaImage::from_fn(320, 180, |x, y| {
            image::Rgba([(x % 255) as u8, (y % 255) as u8, 128, 255])
        });
        img.save(&img_path).expect("save sample png");

        let path_str = img_path.to_string_lossy().into_owned();
        let meta = read_media_metadata(&path_str, false).expect("read_media_metadata should succeed");
        assert_eq!(meta.width, 320);
        assert_eq!(meta.height, 180);
        assert!(!meta.has_camera_exif);

        let jpeg = decode_local_thumbnail(&path_str, 160).expect("decode_local_thumbnail should succeed");
        assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}


#[cfg(target_os = "macos")]
pub fn delete_photokit_album(id: &str, title: &str, ids: Option<&[String]>) -> Result<(), String> {
    let request = serde_json::json!({ "id": id, "title": title, "assetIds": ids });
    let json = CString::new(request.to_string()).map_err(|e| e.to_string())?;
    match unsafe { mac_delete_photokit_album(json.as_ptr()) } {
        0 => Ok(()),
        -11 => Err("已取消系统删除请求".into()),
        -10 => Err("照片图库权限不足或包含不可删除的项目".into()),
        -12 => Err("相册已变化、包含隐藏项目或不支持删除，请刷新后检查".into()),
        _ => Err("系统未能删除相册，请在「照片」中检查".into()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn delete_photokit_album(_: &str, _: &str, _: Option<&[String]>) -> Result<(), String> {
    Err("仅 macOS 支持删除系统相册".into())
}

#[cfg(target_os = "macos")]
pub fn set_app_icon_svg(svg_bytes: &[u8]) -> Result<(), String> {
    if svg_bytes.is_empty() {
        return Err("empty svg bytes".into());
    }
    let rc = unsafe { mac_set_app_icon_svg(svg_bytes.as_ptr(), svg_bytes.len()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("mac_set_app_icon_svg failed with code {rc}"))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_app_icon_svg(_svg_bytes: &[u8]) -> Result<(), String> {
    Ok(())
}
