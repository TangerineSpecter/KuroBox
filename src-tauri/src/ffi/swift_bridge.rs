use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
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
}

#[cfg(target_os = "macos")]
extern "C" {
    fn mac_bridge_version(out_json_ptr: *mut *mut c_char) -> i32;

    fn mac_decode_thumbnail(
        file_path: *const c_char,
        max_pixel_size: u32,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_photokit_auth_status() -> i32;

    fn mac_enumerate_photokit_assets(limit: u32, out_json_ptr: *mut *mut c_char) -> i32;

    fn mac_fetch_photokit_thumbnail(
        local_id: *const c_char,
        max_pixel_size: u32,
        allow_network: bool,
        out_buf: *mut *mut u8,
        out_len: *mut usize,
    ) -> i32;

    fn mac_delete_photokit_assets(local_ids_json: *const c_char) -> i32;

    fn mac_analyze_image_vision(
        image_bytes: *const u8,
        image_len: usize,
        run_ocr: bool,
        out_result: *mut VisionAnalysisResultRaw,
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
pub fn photokit_auth_status() -> i32 {
    unsafe { mac_photokit_auth_status() }
}

#[cfg(not(target_os = "macos"))]
pub fn photokit_auth_status() -> i32 {
    -1
}

#[cfg(target_os = "macos")]
pub fn enumerate_photokit_assets(limit: u32) -> Result<Vec<PhotoKitAssetRecord>, String> {
    let mut ptr_out: *mut c_char = ptr::null_mut();
    let rc = unsafe { mac_enumerate_photokit_assets(limit, &mut ptr_out) };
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
pub fn enumerate_photokit_assets(_limit: u32) -> Result<Vec<PhotoKitAssetRecord>, String> {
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
pub fn delete_photokit_assets(local_ids: &[String]) -> Result<(), String> {
    let json = serde_json::to_string(local_ids).map_err(|e| e.to_string())?;
    let c_json = CString::new(json).map_err(|e| e.to_string())?;
    let rc = unsafe { mac_delete_photokit_assets(c_json.as_ptr()) };
    if rc == 0 {
        Ok(())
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
pub fn analyze_image_vision(image_bytes: &[u8], run_ocr: bool) -> Result<VisionAnalysis, String> {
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
        mac_analyze_image_vision(image_bytes.as_ptr(), image_bytes.len(), run_ocr, &mut raw)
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
pub fn analyze_image_vision(_image_bytes: &[u8], _run_ocr: bool) -> Result<VisionAnalysis, String> {
    Err("Vision bridge is only available on macOS".into())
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
        assert_eq!(caps.bridge_version, "0.0.1");
        assert!(!caps.os_version.is_empty());
        assert!(caps.supports_aesthetics_v15);

        let review = foundation_review_utility(r#"{"hasBarcode":true}"#)
            .expect("mac_foundation_review_utility should succeed");
        assert!(review.contains("二维码"));
    }
}

