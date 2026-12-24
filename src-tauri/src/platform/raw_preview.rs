//! 跨平台全画幅 RAW 内嵌 JPEG 预览极速提取器（Windows / macOS 通用）。
//! 绝大多数相机 RAW（ARW / CR2 / CR3 / NEF / RAF / DNG / ORF / RW2）内部都嵌有
//! 高分辨率机内预览 JPEG。直接扫描定位最大尺寸的嵌入式 JPEG 段并解码，可将选片切图
//! 耗时从全量显影的 300~800ms 降至 5~15ms，且 Windows 端无需依赖微软 RAW 扩展。

use image::imageops::FilterType;
use image::DynamicImage;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

const RAW_EXTS: &[&str] = &["dng", "arw", "cr2", "cr3", "nef", "raf", "orf", "rw2"];

/// 读取上限：前 32 MiB 足以覆盖绝大多数全画幅机身（Sony / Canon / Nikon / Fuji）的内嵌预览段。
const MAX_SCAN_BYTES: usize = 32 * 1024 * 1024;

pub fn is_raw_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| RAW_EXTS.contains(&s.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// 从内存字节流中扫描所有合法内嵌 JPEG（跳过小于 320px 的极小 EXIF 缩略图），返回分辨率最大的切片。
pub fn find_largest_embedded_jpeg(buf: &[u8]) -> Option<&[u8]> {
    let mut best: Option<(usize, usize, usize)> = None; // (pixel_area, start, end)
    let mut i = 0usize;
    let len = buf.len();

    while i + 4 < len {
        // JPEG SOI + 常见首个标记段 (APP0/APP1/DQT/DHT/SOF)
        if buf[i] == 0xFF
            && buf[i + 1] == 0xD8
            && buf[i + 2] == 0xFF
            && matches!(buf[i + 3], 0xE0..=0xEF | 0xDB | 0xC0 | 0xC2 | 0xC4 | 0xFE)
        {
            if let Some((end, w, h)) = parse_jpeg_segment_bounds(buf, i) {
                let area = (w as usize).saturating_mul(h as usize);
                // 优先选择清晰预览图（长边 >= 320px）；若找不到大图也保留最大可用图
                let score = if w.max(h) >= 320 { area + 1_000_000 } else { area };
                if best.map_or(true, |(best_score, _, _)| score > best_score) {
                    best = Some((score, i, end));
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }

    best.map(|(_, start, end)| &buf[start..end])
}

/// 解析单个 JPEG 段的边界（到 EOI 0xFF 0xD9）并从 SOF 帧头读取宽高。
fn parse_jpeg_segment_bounds(buf: &[u8], start: usize) -> Option<(usize, u32, u32)> {
    let len = buf.len();
    let mut pos = start + 2;
    let mut width = 0u32;
    let mut height = 0u32;

    while pos + 2 <= len {
        if buf[pos] != 0xFF {
            return None;
        }
        while pos < len && buf[pos] == 0xFF {
            pos += 1;
        }
        if pos >= len {
            return None;
        }
        let marker = buf[pos];
        pos += 1;

        match marker {
            0xD9 => {
                // EOI
                if width > 0 && height > 0 && pos > start + 256 {
                    return Some((pos, width, height));
                }
                return None;
            }
            0x01 | 0xD0..=0xD7 => {
                // 无长度字段的独立标记
                continue;
            }
            0xDA => {
                // SOS（Start of Scan）：跳过头后快速扫描熵编码流直至真正 EOI (FF D9)
                if pos + 2 > len {
                    return None;
                }
                let seg_len = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
                if seg_len < 2 || pos + seg_len > len {
                    return None;
                }
                pos += seg_len;
                while pos + 1 < len {
                    if buf[pos] == 0xFF {
                        let next = buf[pos + 1];
                        if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                            pos += 2;
                            continue;
                        }
                        if next == 0xD9 {
                            let end = pos + 2;
                            if width > 0 && height > 0 && end > start + 256 {
                                return Some((end, width, height));
                            }
                            return None;
                        }
                        if next == 0xFF {
                            pos += 1;
                            continue;
                        }
                        // 遇到非预期标记，尝试继续按常规标记解析
                        break;
                    }
                    pos += 1;
                }
            }
            _ => {
                if pos + 2 > len {
                    return None;
                }
                let seg_len = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
                if seg_len < 2 || pos + seg_len > len {
                    return None;
                }
                // SOF0 / SOF1 / SOF2 帧头含图像宽高
                if matches!(marker, 0xC0 | 0xC1 | 0xC2) && seg_len >= 9 {
                    height = u16::from_be_bytes([buf[pos + 3], buf[pos + 4]]) as u32;
                    width = u16::from_be_bytes([buf[pos + 5], buf[pos + 6]]) as u32;
                }
                pos += seg_len;
            }
        }
    }
    None
}

fn apply_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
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

fn read_orientation_from_bytes(buf: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(buf);
    let exif_data = exif::Reader::new().read_from_container(&mut cursor).ok()?;
    exif_data
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
}

/// 提取 RAW 内嵌预览并按 `max_pixel_size` 输出扶正后的 JPEG 字节流。
pub fn extract_raw_preview_jpeg(path: &Path, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    if !is_raw_path(path) {
        return Err("非 RAW 格式文件".into());
    }
    let file = File::open(path).map_err(|e| format!("无法打开 RAW 文件: {e}"))?;
    let mut buf = Vec::new();
    file.take(MAX_SCAN_BYTES as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取 RAW 文件头失败: {e}"))?;

    let jpeg_slice = find_largest_embedded_jpeg(&buf)
        .ok_or_else(|| "RAW 文件中未找到可用的内嵌 JPEG 预览".to_string())?;

    let jpeg_orientation = read_orientation_from_bytes(jpeg_slice);
    let raw_orientation = read_orientation_from_bytes(&buf);
    let img = image::load_from_memory_with_format(jpeg_slice, image::ImageFormat::Jpeg)
        .map_err(|e| format!("解码 RAW 内嵌预览失败: {e}"))?;

    // 优先采用内嵌 JPEG 自身 EXIF 方向（覆盖 CR3/RAF 等非 TIFF 容器）；若内嵌 JPEG 标记为正向且已为竖图或容器无方向信息则不再二次旋转
    let already_portrait = img.height() > img.width();
    let orientation = match jpeg_orientation {
        Some(o) if o != 1 => o,
        Some(1) if already_portrait || raw_orientation.is_none() => 1,
        _ => raw_orientation.unwrap_or(1),
    };

    // 部分全画幅机身（如 Sony/Canon/Nikon）的内嵌预览图本身已按竖拍预旋转，若宽高已是竖图则跳过 90°/270° 旋转防二次横倒
    let oriented = if already_portrait && matches!(orientation, 5..=8) {
        img
    } else {
        apply_orientation(img, orientation)
    };
    let target = max_pixel_size.max(64);
    let (w, h) = (oriented.width(), oriented.height());
    let resized = if w.max(h) > target {
        oriented.resize(target, target, FilterType::Triangle)
    } else {
        oriented
    };

    let mut out = Cursor::new(Vec::new());
    resized
        .to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .map_err(|e| format!("编码 RAW 预览 JPEG 失败: {e}"))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_largest_embedded_jpeg_inside_synthetic_raw_container() {
        let mut small_jpeg = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(160, 120, image::Rgb([40, 50, 60]))
            .write_to(&mut small_jpeg, image::ImageFormat::Jpeg)
            .unwrap();

        let mut large_jpeg = Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1200, 800, image::Rgb([120, 150, 180]))
            .write_to(&mut large_jpeg, image::ImageFormat::Jpeg)
            .unwrap();

        let mut raw_blob = vec![0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00];
        raw_blob.extend_from_slice(&[0u8; 64]);
        raw_blob.extend_from_slice(small_jpeg.get_ref());
        raw_blob.extend_from_slice(&[0xAA; 128]);
        raw_blob.extend_from_slice(large_jpeg.get_ref());
        raw_blob.extend_from_slice(&[0x55; 64]);

        let extracted = find_largest_embedded_jpeg(&raw_blob).expect("should find preview");
        let decoded = image::load_from_memory_with_format(extracted, image::ImageFormat::Jpeg)
            .expect("should decode extracted preview");
        assert_eq!(decoded.width(), 1200);
        assert_eq!(decoded.height(), 800);
    }
}
