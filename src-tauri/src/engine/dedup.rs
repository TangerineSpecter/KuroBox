use image::DynamicImage;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const PARTIAL_CHUNK_BYTES: usize = 16 * 1024;

/// Stage 1 快速局部哈希：取文件头尾各 16KB（小文件直接全量）计算 BLAKE3。
pub fn compute_partial_hash(path: &Path) -> Result<[u8; 32], String> {
    let mut file = File::open(path).map_err(|e| format!("open failed: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("metadata failed: {e}"))?
        .len();

    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; PARTIAL_CHUNK_BYTES];

    if len <= (PARTIAL_CHUNK_BYTES as u64) * 2 {
        loop {
            let n = file.read(&mut buf).map_err(|e| format!("read failed: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        // 使用 read_exact 避免 SMB/NAS/FUSE 挂载盘短读造成相同文件哈希分歧
        file.read_exact(&mut buf)
            .map_err(|e| format!("read head failed: {e}"))?;
        hasher.update(&buf);

        file.seek(SeekFrom::End(-(PARTIAL_CHUNK_BYTES as i64)))
            .map_err(|e| format!("seek tail failed: {e}"))?;
        file.read_exact(&mut buf)
            .map_err(|e| format!("read tail failed: {e}"))?;
        hasher.update(&buf);
    }

    Ok(*hasher.finalize().as_bytes())
}

/// Stage 1 全量字节去重哈希：对局部哈希碰撞的同体积文件计算全量 BLAKE3。
pub fn compute_full_blake3(path: &Path) -> Result<[u8; 32], String> {
    let mut file = File::open(path).map_err(|e| format!("open failed: {e}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("read failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

/// 复用 image crate (opt-level=3) 快速转灰度 + 整数区域均值降采样。
fn fast_luma_bytes(img: &DynamicImage) -> (usize, usize, Vec<u8>) {
    let g = img.to_luma8();
    (g.width() as usize, g.height() as usize, g.into_raw())
}

fn box_downsample_luma(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Vec::new();
    }
    let mut dst = vec![0u8; dw * dh];
    for y in 0..dh {
        let y0 = (y * sh) / dh;
        let y1 = (((y + 1) * sh) / dh).max(y0 + 1).min(sh);
        for x in 0..dw {
            let x0 = (x * sw) / dw;
            let x1 = (((x + 1) * sw) / dw).max(x0 + 1).min(sw);
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for sy in y0..y1 {
                let row = &src[sy * sw..sy * sw + sw];
                for &v in &row[x0..x1] {
                    sum += v as u32;
                    cnt += 1;
                }
            }
            dst[y * dw + x] = if cnt > 0 { (sum / cnt) as u8 } else { 0 };
        }
    }
    dst
}

/// Stage 2 64-bit 差异感知哈希（dHash）：缩放至 9x8 灰度图，比较相邻像素亮度。
pub fn compute_dhash_64(img: &DynamicImage) -> i64 {
    let (w, h, luma) = fast_luma_bytes(img);
    compute_dhash_from_raw(&luma, w, h)
}

#[inline]
fn compute_dhash_from_raw(luma: &[u8], sw: usize, sh: usize) -> i64 {
    let raw = box_downsample_luma(luma, sw, sh, 9, 8);
    if raw.len() < 72 {
        return 0;
    }
    let mut hash: u64 = 0;
    let mut bit = 0u32;
    for y in 0..8usize {
        let row = &raw[y * 9..(y + 1) * 9];
        for x in 0..8usize {
            if row[x] > row[x + 1] {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash as i64
}

pub fn hamming_distance(a: i64, b: i64) -> u32 {
    ((a as u64) ^ (b as u64)).count_ones()
}

/// 基于缩略图计算客观清晰度（拉普拉斯方差近似）与曝光健康度（0~100）。
pub fn compute_quality_metrics(img: &DynamicImage) -> (f32, f32) {
    let (w, h, luma) = fast_luma_bytes(img);
    compute_quality_from_raw(&luma, w, h)
}

/// 单遍灰度复用版本：一次转灰度同时算出 dHash 与 (blur_score, exposure_score)，避免双重彩色缩放与越界检查。
pub fn compute_dhash_and_quality(img: &DynamicImage) -> (i64, f32, f32) {
    let (w, h, luma) = fast_luma_bytes(img);
    let (blur, exposure) = compute_quality_from_raw(&luma, w, h);
    let dhash = compute_dhash_from_raw(&luma, w, h);
    (dhash, blur, exposure)
}

#[inline]
fn compute_quality_from_raw(luma: &[u8], sw: usize, sh: usize) -> (f32, f32) {
    let owned;
    let (raw, w, h) = if sw > 160 || sh > 160 {
        let scale = 160.0f32 / (sw.max(sh) as f32);
        let nw = ((sw as f32 * scale).round() as usize).max(1);
        let nh = ((sh as f32 * scale).round() as usize).max(1);
        owned = box_downsample_luma(luma, sw, sh, nw, nh);
        (owned.as_slice(), nw, nh)
    } else {
        (luma, sw, sh)
    };
    if w < 3 || h < 3 {
        return (50.0, 50.0);
    }

    let total_pixels = (w * h) as u64;
    let mut clipped_pixels = 0u64;
    for &v in raw {
        if v <= 5 || v >= 250 {
            clipped_pixels += 1;
        }
    }

    let mut lap_sum = 0.0f64;
    let mut lap_sq_sum = 0.0f64;
    for y in 1..(h - 1) {
        let row_u = &raw[(y - 1) * w..y * w];
        let row_c = &raw[y * w..(y + 1) * w];
        let row_d = &raw[(y + 1) * w..(y + 2) * w];
        for x in 1..(w - 1) {
            let lap = (row_u[x] as i32
                + row_d[x] as i32
                + row_c[x - 1] as i32
                + row_c[x + 1] as i32
                - 4 * (row_c[x] as i32)) as f64;
            lap_sum += lap;
            lap_sq_sum += lap * lap;
        }
    }

    let lap_count = ((h - 2) * (w - 2)) as f64;
    let mean = lap_sum / lap_count.max(1.0);
    let variance = (lap_sq_sum / lap_count.max(1.0) - mean * mean).max(0.0);
    let blur_score = ((variance / 850.0).sqrt().min(1.0) * 100.0) as f32;

    let clip_ratio = (clipped_pixels as f64) / (total_pixels.max(1) as f64);
    let exposure_score = ((1.0 - (clip_ratio * 2.2).min(1.0)) * 100.0) as f32;

    (blur_score, exposure_score)
}
