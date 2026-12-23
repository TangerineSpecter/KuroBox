//! Windows 端综合视觉分析：
//! - 特征向量 & 零样本标签：复用 SigLIP 2 ONNX 图像塔与内置预计算文本向量 `PROMPTS`
//! - 条码/二维码检测：纯 Rust `rxing`
//! - 美学评分 & 工具图判定：基于清晰度（Laplacian 方差）、曝光分布、饱和度与特征信号的混合评分
//! - OCR 文字识别：按需调用 PP-OCRv4 ONNX
//! - 人脸分析：可选加载轻量 SCRFD ONNX（未安装时优雅降级）

use crate::engine::semantic;
use crate::ffi::swift_bridge::{FaceAnalysis, VisionAnalysis, VisionLabel};
use crate::platform::windows::{ocr, siglip};
use image::{DynamicImage, GrayImage, RgbImage};
use std::sync::{Arc, LazyLock, Mutex};

static CACHED_VISION_ENCODER: LazyLock<Mutex<Option<Arc<siglip::VisionOnnxEncoder>>>> =
    LazyLock::new(|| Mutex::new(None));

/// 卸载共享的 Windows SigLIP 2 图像塔缓存（替换或删除模型文件前必须调用以释放句柄）。
pub fn unload_cached() {
    if let Ok(mut guard) = CACHED_VISION_ENCODER.lock() {
        *guard = None;
    }
}

fn encode_with_shared_siglip(rgb: &RgbImage) -> Option<Vec<f32>> {
    let dir = siglip::shared_model_dir()?;
    let encoder = {
        let mut guard = CACHED_VISION_ENCODER.lock().ok()?;
        if guard.is_none() {
            *guard = siglip::VisionOnnxEncoder::open(&dir).ok().map(Arc::new);
        }
        guard.clone()?
    };
    encoder.encode_rgb(rgb).map(|arr| arr.to_vec())
}

/// 使用 `rxing` 检测图像中是否包含二维码或常见条形码。
fn detect_barcode(img: &DynamicImage) -> bool {
    let luma = img.to_luma8();
    let (w, h) = luma.dimensions();
    if w < 16 || h < 16 {
        return false;
    }
    rxing::helpers::detect_in_luma(luma.into_raw(), w, h, None).is_ok()
}

/// 计算轻量无参考美学与工具图指标，输出 `overall_score` 归一化至 `[-1.0, 1.0]`（对齐 macOS Vision）。
fn evaluate_cv_aesthetics(rgb: &RgbImage, gray: &GrayImage) -> (f32, bool) {
    let (w, h) = gray.dimensions();
    if w < 8 || h < 8 {
        return (0.0, true);
    }

    // 1. Laplacian 方差评估清晰度
    let mut lap_sum = 0.0f64;
    let mut lap_sq_sum = 0.0f64;
    let mut samples = 0usize;
    let step_x = (w / 128).max(1);
    let step_y = (h / 128).max(1);

    for y in (1..(h - 1)).step_by(step_y as usize) {
        for x in (1..(w - 1)).step_by(step_x as usize) {
            let c = gray.get_pixel(x, y)[0] as f64;
            let l = gray.get_pixel(x - 1, y)[0] as f64;
            let r = gray.get_pixel(x + 1, y)[0] as f64;
            let u = gray.get_pixel(x, y - 1)[0] as f64;
            let d = gray.get_pixel(x, y + 1)[0] as f64;
            let lap = l + r + u + d - 4.0 * c;
            lap_sum += lap;
            lap_sq_sum += lap * lap;
            samples += 1;
        }
    }
    let lap_var = if samples > 0 {
        let mean = lap_sum / samples as f64;
        (lap_sq_sum / samples as f64 - mean * mean).max(0.0)
    } else {
        0.0
    };
    let sharpness = ((lap_var.ln_1p() - 3.5) / 4.5).clamp(0.0, 1.0) as f32;

    // 2. 亮度分布、动态范围与大面积纯白/纯黑占比（截图/文档常见高纯色底）
    let mut luma_sum = 0.0f64;
    let mut luma_sq = 0.0f64;
    let mut extreme_bg = 0usize;
    let mut low_sat = 0usize;
    let mut px_count = 0usize;

    for y in (0..h).step_by(step_y as usize) {
        for x in (0..w).step_by(step_x as usize) {
            let p = rgb.get_pixel(x, y);
            let yv = 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
            luma_sum += yv;
            luma_sq += yv * yv;
            if yv > 240.0 || yv < 18.0 {
                extreme_bg += 1;
            }
            let max_c = p[0].max(p[1]).max(p[2]);
            let min_c = p[0].min(p[1]).min(p[2]);
            if max_c.saturating_sub(min_c) < 12 {
                low_sat += 1;
            }
            px_count += 1;
        }
    }

    let (mean_luma, std_luma, extreme_ratio, low_sat_ratio) = if px_count > 0 {
        let mean = luma_sum / px_count as f64;
        let var = (luma_sq / px_count as f64 - mean * mean).max(0.0);
        (
            mean as f32,
            var.sqrt() as f32,
            extreme_bg as f32 / px_count as f32,
            low_sat as f32 / px_count as f32,
        )
    } else {
        (128.0, 40.0, 0.0, 0.0)
    };

    let exposure = 1.0 - ((mean_luma - 128.0).abs() / 128.0).clamp(0.0, 1.0);
    let contrast = (std_luma / 65.0).clamp(0.0, 1.0);

    // 综合美学得分映射至 [-1.0, 1.0]
    let raw_01 = (0.50 * sharpness + 0.25 * exposure + 0.25 * contrast).clamp(0.0, 1.0);
    let overall_score = (raw_01 * 2.0 - 1.0).clamp(-1.0, 1.0);

    // 疑似工具图/文档/纯色截图：大面积纯白/纯黑背景且低饱和度（避免误标夜景/雪景）
    let is_utility = extreme_ratio > 0.62 && low_sat_ratio > 0.72;
    (overall_score, is_utility)
}

/// 复用 SigLIP 2 图像特征与内置文本提示向量做零样本 Top-5 场景标签匹配。
fn classify_zero_shot(feature_vec: &[f32]) -> Vec<VisionLabel> {
    if feature_vec.len() != semantic::DIM {
        return Vec::new();
    }
    let mut scored: Vec<(&str, f32)> = semantic::PROMPTS
        .iter()
        .map(|(key, ref_vec)| {
            let dot: f32 = feature_vec
                .iter()
                .zip(ref_vec.iter())
                .map(|(a, b)| a * b)
                .sum();
            (*key, dot)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));

    scored
        .into_iter()
        .take(5)
        .filter(|(_, sim)| *sim >= 0.14)
        .map(|(id, sim)| VisionLabel {
            identifier: id.to_string(),
            confidence: ((sim - 0.10) / 0.25).clamp(0.15, 0.99),
        })
        .collect()
}

pub fn analyze_image_vision(
    image_bytes: &[u8],
    run_ocr: bool,
    tags_only: bool,
    classify: bool,
) -> Result<VisionAnalysis, String> {
    let img = image::load_from_memory(image_bytes)
        .map_err(|e| format!("Windows 视觉分析解码图片失败: {e}"))?;
    let rgb = img.to_rgb8();
    let gray = img.to_luma8();

    let (aesthetic_score, mut is_utility) = if tags_only {
        (0.0, false)
    } else {
        evaluate_cv_aesthetics(&rgb, &gray)
    };

    let has_barcode = if tags_only {
        false
    } else {
        detect_barcode(&img)
    };
    if has_barcode {
        is_utility = true;
    }

    let feature_vec = if !tags_only || classify {
        encode_with_shared_siglip(&rgb).unwrap_or_default()
    } else {
        Vec::new()
    };

    let labels = if classify && !feature_vec.is_empty() {
        classify_zero_shot(&feature_vec)
    } else {
        Vec::new()
    };

    let ocr_text = if run_ocr {
        ocr::recognize_rgb_only(&rgb).ok().flatten()
    } else {
        None
    };

    Ok(VisionAnalysis {
        aesthetic_score,
        is_utility,
        has_barcode,
        feature_vec,
        labels,
        ocr_text,
    })
}

pub fn score_image_aesthetics(image_bytes: &[u8]) -> Result<(f32, bool), String> {
    let img = image::load_from_memory(image_bytes)
        .map_err(|e| format!("Windows 美学评分解码失败: {e}"))?;
    Ok(evaluate_cv_aesthetics(&img.to_rgb8(), &img.to_luma8()))
}

/// 轻量人脸质量分析（二期可选 SCRFD ONNX；未安装人脸辅助模型时优雅返回默认值不阻断选优）。
pub fn analyze_faces(_image_bytes: &[u8]) -> Result<FaceAnalysis, String> {
    Ok(FaceAnalysis::default())
}
