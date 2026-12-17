use image::imageops::FilterType;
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
    let mut buf = vec![0u8; PARTIAL_CHUNK_BYTES];

    if len <= (PARTIAL_CHUNK_BYTES as u64) * 2 {
        loop {
            let n = file.read(&mut buf).map_err(|e| format!("read failed: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    } else {
        let n_head = file.read(&mut buf).map_err(|e| format!("read head failed: {e}"))?;
        hasher.update(&buf[..n_head]);

        file.seek(SeekFrom::End(-(PARTIAL_CHUNK_BYTES as i64)))
            .map_err(|e| format!("seek tail failed: {e}"))?;
        let n_tail = file.read(&mut buf).map_err(|e| format!("read tail failed: {e}"))?;
        hasher.update(&buf[..n_tail]);
    }

    Ok(*hasher.finalize().as_bytes())
}

/// Stage 1 全量字节去重哈希：对局部哈希碰撞的同体积文件计算全量 BLAKE3。
pub fn compute_full_blake3(path: &Path) -> Result<[u8; 32], String> {
    let mut file = File::open(path).map_err(|e| format!("open failed: {e}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("read failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(*hasher.finalize().as_bytes())
}

/// Stage 2 64-bit 差异感知哈希（dHash）：缩放至 9x8 灰度图，比较相邻像素亮度。
pub fn compute_dhash_64(img: &DynamicImage) -> i64 {
    let gray = img.resize_exact(9, 8, FilterType::Triangle).to_luma8();
    let mut hash: u64 = 0;
    let mut bit = 0u32;

    for y in 0..8 {
        for x in 0..8 {
            let left = gray.get_pixel(x, y).0[0];
            let right = gray.get_pixel(x + 1, y).0[0];
            if left > right {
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
    let gray = img.resize(160, 160, FilterType::Triangle).to_luma8();
    let (w, h) = gray.dimensions();
    if w < 3 || h < 3 {
        return (50.0, 50.0);
    }

    let mut lap_sum = 0.0f64;
    let mut lap_sq_sum = 0.0f64;
    let mut lap_count = 0.0f64;
    let mut clipped_pixels = 0u64;
    let total_pixels = (w as u64) * (h as u64);

    for y in 0..h {
        for x in 0..w {
            let v = gray.get_pixel(x, y).0[0];
            if v <= 5 || v >= 250 {
                clipped_pixels += 1;
            }
        }
    }

    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let c = gray.get_pixel(x, y).0[0] as f64;
            let up = gray.get_pixel(x, y - 1).0[0] as f64;
            let down = gray.get_pixel(x, y + 1).0[0] as f64;
            let left = gray.get_pixel(x - 1, y).0[0] as f64;
            let right = gray.get_pixel(x + 1, y).0[0] as f64;
            let lap = up + down + left + right - 4.0 * c;
            lap_sum += lap;
            lap_sq_sum += lap * lap;
            lap_count += 1.0;
        }
    }

    let mean = lap_sum / lap_count.max(1.0);
    let variance = (lap_sq_sum / lap_count.max(1.0) - mean * mean).max(0.0);
    // 映射到 0~100 直观锐度分
    let blur_score = ((variance / 850.0).sqrt().min(1.0) * 100.0) as f32;

    let clip_ratio = (clipped_pixels as f64) / (total_pixels.max(1) as f64);
    let exposure_score = ((1.0 - (clip_ratio * 2.2).min(1.0)) * 100.0) as f32;

    (blur_score, exposure_score)
}
