//! 纯 Rust EXIF 元数据零解码解析与 Orientation 自动扶正工具。
//! 在 Windows 端作为主元数据读取通道，在双端也用于 `image` 回退解码时的方向扶正。

use crate::ffi::swift_bridge::MediaMetadata;
use chrono::{Local, NaiveDateTime, TimeZone};
use exif::{In, Reader, Tag};
use image::DynamicImage;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

fn parse_exif_datetime(raw: &str) -> i64 {
    let trimmed = raw.trim().trim_matches('"');
    for fmt in ["%Y:%m:%d %H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
                return dt.timestamp();
            }
            return naive.and_utc().timestamp();
        }
    }
    0
}

/// 读取图片的 EXIF Orientation 值（1..=8），不存在时返回 1。
pub fn read_orientation(path: &Path) -> u32 {
    let Ok(file) = File::open(path) else {
        return 1;
    };
    let mut reader = BufReader::new(file);
    let Ok(exif_data) = Reader::new().read_from_container(&mut reader) else {
        return 1;
    };
    exif_data
        .get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1)
}

/// 按 EXIF Orientation（1..=8）旋转或翻转图像，保证竖拍手机照片不横置。
pub fn apply_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// 打开图片并根据 EXIF Orientation 自动扶正（通过魔数识别真实格式，容忍伪扩展名）。
pub fn open_image_oriented(path: &Path) -> Result<DynamicImage, String> {
    let orientation = read_orientation(path);
    let mut reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?;
    Ok(apply_orientation(img, orientation))
}

/// 在全量解码前先检查像素上限，避免超大图像引发 OOM。
pub fn open_image_oriented_checked(path: &Path, max_pixels: u64) -> Result<DynamicImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if (w as u64).saturating_mul(h as u64) > max_pixels {
        return Err("图片分辨率过高，暂不支持直接处理".into());
    }
    open_image_oriented(path)
}

/// 零完整解码读取本地图片的宽高、EXIF 拍摄时间与相机厂商/型号。
pub fn read_image_metadata_rust(path: &Path) -> Result<MediaMetadata, String> {
    let (mut width, mut height) = image::image_dimensions(path)
        .map(|(w, h)| (w as i32, h as i32))
        .unwrap_or((0, 0));

    let mut taken_at = 0i64;
    let mut make: Option<String> = None;
    let mut model: Option<String> = None;
    let mut has_lens = false;
    let mut orientation = 1u32;

    if let Ok(file) = File::open(path) {
        let mut reader = BufReader::new(file);
        if let Ok(exif_data) = Reader::new().read_from_container(&mut reader) {
            if let Some(o) = exif_data
                .get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0))
            {
                orientation = o;
            }
            for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::DateTime] {
                if let Some(field) = exif_data.get_field(tag, In::PRIMARY) {
                    let ts = parse_exif_datetime(&field.display_value().to_string());
                    if ts > 0 {
                        taken_at = ts;
                        break;
                    }
                }
            }
            make = exif_data
                .get_field(Tag::Make, In::PRIMARY)
                .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
                .filter(|s| !s.is_empty());
            model = exif_data
                .get_field(Tag::Model, In::PRIMARY)
                .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
                .filter(|s| !s.is_empty());
            has_lens = exif_data
                .get_field(Tag::LensModel, In::PRIMARY)
                .is_some_and(|f| !f.display_value().to_string().trim_matches('"').trim().is_empty());

            // 某些容器（如部分 HEIF/TIFF）`image_dimensions` 不支持，尝试从 EXIF 补全尺寸
            if width == 0 || height == 0 {
                width = exif_data
                    .get_field(Tag::PixelXDimension, In::PRIMARY)
                    .or_else(|| exif_data.get_field(Tag::ImageWidth, In::PRIMARY))
                    .and_then(|f| f.value.get_uint(0))
                    .unwrap_or(0) as i32;
                height = exif_data
                    .get_field(Tag::PixelYDimension, In::PRIMARY)
                    .or_else(|| exif_data.get_field(Tag::ImageLength, In::PRIMARY))
                    .and_then(|f| f.value.get_uint(0))
                    .unwrap_or(0) as i32;
            }
        }
    }

    if (5..=8).contains(&orientation) {
        std::mem::swap(&mut width, &mut height);
    }

    let has_camera_exif = make.is_some() || model.is_some() || has_lens;
    Ok(MediaMetadata {
        width,
        height,
        duration: 0.0,
        taken_at,
        has_camera_exif,
        make,
        model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_transform_swaps_dimensions_on_90_deg() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::new(40, 20));
        let rotated = apply_orientation(img, 6);
        assert_eq!(rotated.width(), 20);
        assert_eq!(rotated.height(), 40);
    }
}
