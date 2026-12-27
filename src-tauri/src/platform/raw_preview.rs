//! 跨平台全画幅 RAW 内嵌 JPEG 预览极速提取器（Windows / macOS 通用）。
//! 绝大多数相机 RAW（ARW / CR2 / CR3 / NEF / RAF / DNG / ORF / RW2）内部都嵌有
//! 高分辨率机内预览 JPEG。直接扫描定位最大尺寸的嵌入式 JPEG 段并解码，可将选片切图
//! 耗时从全量显影的 300~800ms 降至 5~15ms，且 Windows 端无需依赖微软 RAW 扩展。

use crate::platform::exif_util::apply_orientation;
use image::imageops::FilterType;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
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

fn read_orientation_from_bytes(buf: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(buf);
    let exif_data = exif::Reader::new().read_from_container(&mut cursor).ok()?;
    exif_data
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
}

fn read_u16(b: &[u8], off: usize, le: bool) -> Option<u16> {
    let s: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(if le { u16::from_le_bytes(s) } else { u16::from_be_bytes(s) })
}

fn read_u32(b: &[u8], off: usize, le: bool) -> Option<u32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
}

/// 极速 TIFF/IFD 预览图偏移定位：直接 seek 读取最大内嵌 JPEG 段（约 100KB~2MB），避免 32 MiB 全文件线性扫描。
fn try_read_tiff_preview_jpeg(file: &mut File, file_len: u64) -> Option<(Vec<u8>, Option<u32>)> {
    let mut header = [0u8; 8];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut header).ok()?;
    let le = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_u16(&header, 2, le)?;
    if magic != 42 {
        return None;
    }
    let first_ifd = read_u32(&header, 4, le)? as u64;
    if first_ifd < 8 || first_ifd >= file_len {
        return None;
    }

    let mut stack = vec![first_ifd];
    let mut visited = Vec::with_capacity(8);
    let mut best: Option<(u64, u32)> = None;
    let mut raw_orientation: Option<u32> = None;

    while let Some(ifd_off) = stack.pop() {
        if visited.len() >= 16 || visited.contains(&ifd_off) || ifd_off + 2 > file_len {
            continue;
        }
        visited.push(ifd_off);

        let mut count_buf = [0u8; 2];
        if file.seek(SeekFrom::Start(ifd_off)).is_err() || file.read_exact(&mut count_buf).is_err() {
            continue;
        }
        let entry_count = read_u16(&count_buf, 0, le)? as usize;
        if entry_count == 0 || entry_count > 512 {
            continue;
        }
        let entries_bytes_len = entry_count * 12 + 4;
        if ifd_off + 2 + entries_bytes_len as u64 > file_len {
            continue;
        }
        let mut entries = vec![0u8; entries_bytes_len];
        if file.read_exact(&mut entries).is_err() {
            continue;
        }

        let mut jpg_off: Option<u32> = None;
        let mut jpg_len: Option<u32> = None;
        for i in 0..entry_count {
            let e = &entries[i * 12..(i + 1) * 12];
            let tag = read_u16(e, 0, le)?;
            let typ = read_u16(e, 2, le)?;
            let count = read_u32(e, 4, le)?;
            match tag {
                0x0112 if raw_orientation.is_none() && typ == 3 && count >= 1 => {
                    raw_orientation = read_u16(e, 8, le).map(u32::from);
                }
                0x0201 if typ == 4 && count == 1 => {
                    jpg_off = read_u32(e, 8, le);
                }
                0x0202 if typ == 4 && count == 1 => {
                    jpg_len = read_u32(e, 8, le);
                }
                0x014A if typ == 4 || typ == 13 => {
                    if count == 1 {
                        if let Some(sub) = read_u32(e, 8, le) {
                            stack.push(sub as u64);
                        }
                    } else if count <= 8 {
                        let ptr = read_u32(e, 8, le)? as u64;
                        let byte_len = (count as usize) * 4;
                        if ptr + byte_len as u64 <= file_len {
                            let mut sub_buf = vec![0u8; byte_len];
                            if file.seek(SeekFrom::Start(ptr)).is_ok()
                                && file.read_exact(&mut sub_buf).is_ok()
                            {
                                for k in 0..(count as usize) {
                                    if let Some(sub) = read_u32(&sub_buf, k * 4, le) {
                                        stack.push(sub as u64);
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if let (Some(off), Some(len)) = (jpg_off, jpg_len) {
            let off64 = off as u64;
            if len >= 256 && off64 + (len as u64) <= file_len {
                if best.is_none_or(|(_, blen)| len > blen) {
                    best = Some((off64, len));
                }
            }
        }

        let next_ifd = read_u32(&entries, entry_count * 12, le).unwrap_or(0) as u64;
        if next_ifd >= 8 && next_ifd < file_len {
            stack.push(next_ifd);
        }
    }

    let (off, len) = best?;
    let mut jpeg = vec![0u8; len as usize];
    file.seek(SeekFrom::Start(off)).ok()?;
    file.read_exact(&mut jpeg).ok()?;
    if jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some((jpeg, raw_orientation))
    } else {
        None
    }
}

/// 提取 RAW 内嵌预览并按 `max_pixel_size` 输出扶正后的 JPEG 字节流。
pub fn extract_raw_preview_jpeg(path: &Path, max_pixel_size: u32) -> Result<Vec<u8>, String> {
    if !is_raw_path(path) {
        return Err("非 RAW 格式文件".into());
    }
    let mut file = File::open(path).map_err(|e| format!("无法打开 RAW 文件: {e}"))?;
    let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);

    // 优先走 TIFF/IFD 偏移直读（ARW/NEF/DNG/CR2/ORF/RW2 降低 50x~100x I/O），失败时回退扫描
    let (jpeg_owned, raw_orientation) = if let Some(hit) = try_read_tiff_preview_jpeg(&mut file, file_len) {
        hit
    } else {
        let _ = file.seek(SeekFrom::Start(0));
        let mut buf = Vec::new();
        file.take(MAX_SCAN_BYTES as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取 RAW 文件头失败: {e}"))?;
        let slice = find_largest_embedded_jpeg(&buf)
            .ok_or_else(|| "RAW 文件中未找到可用的内嵌 JPEG 预览".to_string())?;
        let ori = read_orientation_from_bytes(&buf);
        (slice.to_vec(), ori)
    };

    let jpeg_orientation = read_orientation_from_bytes(&jpeg_owned);
    let img = image::load_from_memory_with_format(&jpeg_owned, image::ImageFormat::Jpeg)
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
