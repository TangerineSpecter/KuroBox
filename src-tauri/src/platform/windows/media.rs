use crate::ffi::swift_bridge::MediaMetadata;
use crate::platform::{decode_thumbnail_rust_oriented, exif_util, windows::fs as win_fs};
use std::io::Cursor;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, PSGetPropertyKeyFromName, SHGetPropertyStoreFromParsingName, GPS_DEFAULT,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_INCACHEONLY,
    SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
};

struct ComGuard(bool);
impl ComGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn hbitmap_to_jpeg(hbitmap: HBITMAP) -> Result<Vec<u8>, String> {
    unsafe {
        let mut bmp = BITMAP::default();
        if GetObjectW(
            hbitmap,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut _),
        ) == 0
        {
            return Err("GetObjectW failed".into());
        }
        if bmp.bmWidth <= 0 || bmp.bmHeight == 0 {
            return Err("缩略图位图尺寸无效".into());
        }
        let width = bmp.bmWidth as u32;
        let height = bmp.bmHeight.unsigned_abs();
        if width > 8192 || height > 8192 {
            return Err("缩略图位图尺寸超出安全上限".into());
        }
        let bgra_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "缩略图缓冲区大小溢出".to_string())?;
        let rgb_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(3))
            .ok_or_else(|| "缩略图 RGB 缓冲区大小溢出".to_string())?;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; bgra_len];
        let hdc = GetDC(None);
        if hdc.is_invalid() {
            return Err("GetDC 失败".into());
        }
        let lines = GetDIBits(
            hdc,
            hbitmap,
            0,
            height,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, hdc);
        if lines == 0 {
            return Err("GetDIBits failed".into());
        }

        let mut rgb = Vec::with_capacity(rgb_len);
        for px in bgra.chunks_exact(4) {
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }

        let img = image::RgbImage::from_raw(width, height, rgb)
            .ok_or_else(|| "构造缩略图 RGB 缓冲失败".to_string())?;
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
        Ok(cursor.into_inner())
    }
}

/// 通过 Windows Shell `IShellItemImageFactory` 硬件级提取缩略图（支持视频首帧、HEIC、RAW 及 OneDrive 本地缓存）。
pub fn decode_shell_thumbnail(
    path: &Path,
    max_pixel_size: u32,
    cache_only: bool,
) -> Result<Vec<u8>, String> {
    let _com = ComGuard::init();
    let wide = to_wide_null(path);
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }
            .map_err(|e| format!("SHCreateItemFromParsingName failed: {e}"))?;

    let side = max_pixel_size.max(64) as i32;
    let mut flags = SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK | SIIGBF_THUMBNAILONLY;
    if cache_only {
        flags |= SIIGBF_INCACHEONLY;
    }

    let hbitmap = unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }
        .map_err(|e| format!("IShellItemImageFactory::GetImage failed: {e}"))?;

    let result = hbitmap_to_jpeg(hbitmap);
    unsafe {
        let _ = DeleteObject(hbitmap);
    }
    result
}

fn read_prop_u64(store: &IPropertyStore, prop_name: &str) -> Option<u64> {
    let wide: Vec<u16> = prop_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = Default::default();
    unsafe {
        PSGetPropertyKeyFromName(PCWSTR(wide.as_ptr()), &mut key).ok()?;
        let val = store.GetValue(&key).ok()?;
        let text = val.to_string();
        text.trim().parse::<u64>().ok()
    }
}

/// 读取 Windows 本地图片 EXIF 或本地视频尺寸/时长元数据。
pub fn read_media_metadata(file_path: &str, is_video: bool) -> Result<MediaMetadata, String> {
    let path = Path::new(file_path);
    if win_fs::is_cloud_placeholder(path) {
        // 云端按需占位符绝不直接打开文件，防止触发 OneDrive 自动下载原图
        return Ok(MediaMetadata::default());
    }
    if !is_video {
        return exif_util::read_image_metadata_rust(path);
    }

    let _com = ComGuard::init();
    let wide = to_wide_null(path);
    let Ok(store) = (unsafe {
        SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(
            PCWSTR(wide.as_ptr()),
            None,
            GPS_DEFAULT,
        )
    }) else {
        return Ok(MediaMetadata::default());
    };

    // System.Media.Duration 单位为 100ns ticks
    let duration_100ns = read_prop_u64(&store, "System.Media.Duration").unwrap_or(0);
    let width = read_prop_u64(&store, "System.Video.FrameWidth").unwrap_or(0) as i32;
    let height = read_prop_u64(&store, "System.Video.FrameHeight").unwrap_or(0) as i32;

    Ok(MediaMetadata {
        width,
        height,
        duration: duration_100ns as f64 / 10_000_000.0,
        taken_at: 0,
        has_camera_exif: false,
        make: None,
        model: None,
    })
}

/// Windows 本地图片缩略图解码：常规格式走 `image` + EXIF 扶正，HEIC/RAW/云端占位符走 Shell/WIC。
pub fn decode_local_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let path = Path::new(file_path);
    if win_fs::is_cloud_placeholder(path) {
        return decode_shell_thumbnail(path, max_pixel_size, true);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let is_raw = crate::platform::raw_preview::is_raw_path(path);
    if is_raw {
        if let Ok(bytes) =
            crate::platform::raw_preview::extract_raw_preview_jpeg(path, max_pixel_size)
        {
            return Ok(bytes);
        }
    }
    let is_native_shell_first = is_raw
        || matches!(ext.as_str(), "heic" | "heif" | "avif");
    if is_native_shell_first {
        return decode_shell_thumbnail(path, max_pixel_size, false)
            .or_else(|_| decode_thumbnail_rust_oriented(path, max_pixel_size));
    }
    decode_thumbnail_rust_oriented(path, max_pixel_size)
        .or_else(|_| decode_shell_thumbnail(path, max_pixel_size, false))
}

/// Windows 本地视频首帧封面提取（优先 Shell 硬件抽帧，绝不整片解码）。
pub fn decode_video_thumbnail(file_path: &str, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    let path = Path::new(file_path);
    let cache_only = win_fs::is_cloud_placeholder(path);
    decode_shell_thumbnail(path, max_pixel_size, cache_only)
}
