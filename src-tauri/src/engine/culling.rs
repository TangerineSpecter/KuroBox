//! 全画幅 RAW / 摄影智能选片引擎：
//! - 3×3 局部区域锐度分析（保护 f/1.4 大光圈虚化背景，避免人像神图被误判模糊）
//! - 高光死白 / 暗部死黑直方图截断检测
//! - 基于内容标签与人脸信号的摄影主题识别（人像 / 风光 / 动物 / 夜景 / 美食 / 通用）
//! - 分主题 1~5 星自动评星 + 废片判定 + 连拍/相似组内优中选优
//! - 标准 XMP Sidecar (.xmp) 读写（互通 Lightroom / Capture One / Bridge，绝不改原图）

use image::DynamicImage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoTheme {
    Portrait,
    Landscape,
    Animal,
    Night,
    Food,
    General,
}

impl PhotoTheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
            Self::Animal => "animal",
            Self::Night => "night",
            Self::Food => "food",
            Self::General => "general",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Portrait => "人像",
            Self::Landscape => "风光",
            Self::Animal => "动物",
            Self::Night => "夜景",
            Self::Food => "静物美食",
            Self::General => "通用",
        }
    }

    pub fn from_preset(preset: Option<&str>) -> Option<Self> {
        match preset.map(str::trim).unwrap_or("auto") {
            "portrait" => Some(Self::Portrait),
            "landscape" => Some(Self::Landscape),
            "animal" => Some(Self::Animal),
            "night" => Some(Self::Night),
            "food" => Some(Self::Food),
            "general" => Some(Self::General),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ImageOpticalMetrics {
    /// 主体/焦点区域锐度 [0, 100]（取 3×3 网格中最锐利的 Top-2 焦点区与中心加权，无视大光圈虚化背景）
    pub subject_sharpness: f32,
    /// 全图平均锐度 [0, 100]（风光/建筑题材参考）
    pub global_sharpness: f32,
    /// 高光死白像素占比 [0, 100]（亮度 >= 250）
    pub highlight_clip_pct: f32,
    /// 暗部死黑像素占比 [0, 100]（亮度 <= 6）
    pub shadow_clip_pct: f32,
    /// 平均亮度 [0, 255]
    pub mean_luma: f32,
}

/// 从解码后的预览图计算局部主体锐度与高光/暗部剪裁占比（零多余 clone + 原始字节切片单遍统计）。
pub fn analyze_optical_metrics(img: &DynamicImage) -> ImageOpticalMetrics {
    let owned;
    let src = if img.width().max(img.height()) > 640 {
        owned = img.thumbnail(640, 640);
        &owned
    } else {
        img
    };
    let gray = src.to_luma8();
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    if w < 12 || h < 12 {
        return ImageOpticalMetrics {
            subject_sharpness: 50.0,
            global_sharpness: 50.0,
            highlight_clip_pct: 0.0,
            shadow_clip_pct: 0.0,
            mean_luma: 128.0,
        };
    }

    let raw = gray.as_raw();
    let total_px = raw.len();
    let mut highlight_px = 0usize;
    let mut shadow_px = 0usize;
    let mut luma_sum = 0u64;

    for &v in raw {
        luma_sum += v as u64;
        if v >= 250 {
            highlight_px += 1;
        } else if v <= 6 {
            shadow_px += 1;
        }
    }

    let cell_w = (w / 3).max(3);
    let cell_h = (h / 3).max(3);
    let mut cell_scores = [0.0f32; 9];

    for gy in 0..3 {
        let y0 = (gy * cell_h).max(1);
        let y1 = if gy == 2 { h - 1 } else { ((gy + 1) * cell_h).min(h - 1) };
        for gx in 0..3 {
            let x0 = (gx * cell_w).max(1);
            let x1 = if gx == 2 { w - 1 } else { ((gx + 1) * cell_w).min(w - 1) };

            let mut grad_sum = 0.0f64;
            let mut count = 0usize;
            for y in (y0..y1).step_by(2) {
                let row_u = &raw[(y - 1) * w..y * w];
                let row_c = &raw[y * w..(y + 1) * w];
                let row_d = &raw[(y + 1) * w..(y + 2) * w];
                for x in (x0..x1).step_by(2) {
                    let c = row_c[x] as i32;
                    let l = row_c[x - 1] as i32;
                    let r = row_c[x + 1] as i32;
                    let u = row_u[x] as i32;
                    let d = row_d[x] as i32;
                    let lap = (l + r + u + d - 4 * c).abs() as f64;
                    let gx_v = (r - l).abs() as f64;
                    let gy_v = (d - u).abs() as f64;
                    grad_sum += lap * 0.55 + (gx_v + gy_v) * 0.225;
                    count += 1;
                }
            }
            let mean_grad = if count > 0 { grad_sum / count as f64 } else { 0.0 };
            let norm = ((mean_grad.ln_1p() - 0.65) / 2.25 * 100.0).clamp(0.0, 100.0) as f32;
            cell_scores[gy * 3 + gx] = norm;
        }
    }

    let center = cell_scores[4];
    let mut sorted = cell_scores;
    sorted.sort_by(|a, b| b.total_cmp(a));
    let top2_avg = (sorted[0] + sorted[1]) * 0.5;
    let subject_sharpness = (top2_avg * 0.78 + center * 0.22).clamp(0.0, 100.0);
    let global_sharpness = (cell_scores.iter().sum::<f32>() / 9.0).clamp(0.0, 100.0);

    let denom = total_px.max(1) as f32;
    ImageOpticalMetrics {
        subject_sharpness: (subject_sharpness * 10.0).round() / 10.0,
        global_sharpness: (global_sharpness * 10.0).round() / 10.0,
        highlight_clip_pct: ((highlight_px as f32 / denom * 100.0) * 10.0).round() / 10.0,
        shadow_clip_pct: ((shadow_px as f32 / denom * 100.0) * 10.0).round() / 10.0,
        mean_luma: (luma_sum as f64 / denom as f64) as f32,
    }
}

/// 根据已有内容标签、人脸检测与亮度特征自动识别摄影主题。
pub fn detect_photo_theme(
    tags: &[String],
    has_face: bool,
    mean_luma: f32,
    preset: Option<&str>,
) -> PhotoTheme {
    if let Some(forced) = PhotoTheme::from_preset(preset) {
        return forced;
    }
    let has_tag = |candidates: &[&str]| {
        tags.iter()
            .any(|t| candidates.iter().any(|c| t.eq_ignore_ascii_case(c)))
    };

    if has_face || has_tag(&["people", "portrait", "selfie", "wedding", "group"]) {
        return PhotoTheme::Portrait;
    }
    if has_tag(&["cat", "dog", "animal", "bird", "wildlife", "pet"]) {
        return PhotoTheme::Animal;
    }
    if has_tag(&["night", "night_sky", "fireworks", "starry"]) || mean_luma < 42.0 {
        return PhotoTheme::Night;
    }
    if has_tag(&["food", "drink", "coffee", "dessert"]) {
        return PhotoTheme::Food;
    }
    if has_tag(&["scenery", "landscape", "building", "mountain", "sea", "sunset", "sky"]) {
        return PhotoTheme::Landscape;
    }
    PhotoTheme::General
}

#[derive(Debug, Clone)]
pub struct CullingInput {
    pub asset_id: i64,
    pub theme: PhotoTheme,
    pub subject_sharpness: f32,
    pub global_sharpness: f32,
    pub highlight_clip_pct: f32,
    pub shadow_clip_pct: f32,
    pub aesthetic_score: Option<f32>, // [-1, 1]
    pub overall_score: Option<f32>,   // [0, 100]
    pub has_face: bool,
    pub face_quality: Option<f32>,
    pub has_closed_eye: bool,
    pub has_smile: bool,
    pub is_utility: bool,
    pub is_raw: bool,
    pub is_group_member: bool,
    pub is_group_best: bool,
}

#[derive(Debug, Clone)]
pub struct CullingDecision {
    pub asset_id: i64,
    pub theme: PhotoTheme,
    pub ai_rating: i32, // 1..=5
    pub pick_flag: i32, // -1 废片, 0 未标, 1 留用
    pub quality_score: f32,
    pub reasons: Vec<String>,
}

/// 分主题自动 1~5 星 + 废片评判引擎（过滤 NaN/Inf，禁止非最优连拍将废片提拔为非废片）。
pub fn evaluate_culling(input: &CullingInput) -> CullingDecision {
    let finite = |v: f32, fallback: f32, lo: f32, hi: f32| {
        if v.is_finite() { v.clamp(lo, hi) } else { fallback }
    };
    let subject_sharpness = finite(input.subject_sharpness, 0.0, 0.0, 100.0);
    let global_sharpness = finite(input.global_sharpness, 0.0, 0.0, 100.0);
    let highlight_clip_pct = finite(input.highlight_clip_pct, 0.0, 0.0, 100.0);
    let shadow_clip_pct = finite(input.shadow_clip_pct, 0.0, 0.0, 100.0);

    let mut reasons: Vec<String> = Vec::new();
    let aesthetic_100 = input
        .aesthetic_score
        .filter(|v| v.is_finite())
        .map(|a| ((a + 1.0) * 50.0).clamp(0.0, 100.0))
        .or_else(|| input.overall_score.filter(|v| v.is_finite()).map(|s| s.clamp(0.0, 100.0)))
        .unwrap_or(58.0);

    // 1. 按主题计算曝光健康度与锐度权重
    let (sharpness_score, exposure_score, reject_sharp_thresh, hi_thresh, sh_thresh) =
        match input.theme {
            PhotoTheme::Portrait => (
                subject_sharpness,
                (100.0 - highlight_clip_pct * 2.4 - shadow_clip_pct * 0.9).clamp(0.0, 100.0),
                20.0f32,
                16.0f32,
                48.0f32,
            ),
            PhotoTheme::Landscape => (
                subject_sharpness * 0.55 + global_sharpness * 0.45,
                (100.0 - highlight_clip_pct * 2.8 - shadow_clip_pct * 1.6).clamp(0.0, 100.0),
                22.0f32,
                14.0f32,
                32.0f32,
            ),
            PhotoTheme::Animal => (
                subject_sharpness * 0.85 + global_sharpness * 0.15,
                (100.0 - highlight_clip_pct * 2.2 - shadow_clip_pct * 1.2).clamp(0.0, 100.0),
                21.0f32,
                18.0f32,
                42.0f32,
            ),
            PhotoTheme::Night => (
                subject_sharpness,
                (100.0 - highlight_clip_pct * 2.2 - (shadow_clip_pct - 45.0).max(0.0) * 1.5)
                    .clamp(0.0, 100.0),
                17.0f32,
                18.0f32,
                82.0f32,
            ),
            PhotoTheme::Food | PhotoTheme::General => (
                subject_sharpness * 0.75 + global_sharpness * 0.25,
                (100.0 - highlight_clip_pct * 2.3 - shadow_clip_pct * 1.3).clamp(0.0, 100.0),
                19.0f32,
                18.0f32,
                45.0f32,
            ),
        };

    // 2. 硬伤检测（废片红线）
    let mut hard_reject = false;
    if sharpness_score < reject_sharp_thresh {
        hard_reject = true;
        reasons.push(if input.theme == PhotoTheme::Portrait {
            "主体/眼部脱焦".into()
        } else {
            "画面明显失焦".into()
        });
    }
    if input.has_face && input.has_closed_eye {
        hard_reject = true;
        reasons.push("人物闭眼".into());
    }
    if highlight_clip_pct >= hi_thresh {
        hard_reject = true;
        reasons.push(format!("高光过曝 {:.0}%", highlight_clip_pct));
    }
    if shadow_clip_pct >= sh_thresh {
        hard_reject = true;
        reasons.push(format!("暗部死黑 {:.0}%", shadow_clip_pct));
    }
    if input.is_utility {
        hard_reject = true;
        reasons.push("疑似工具/误拍图".into());
    }

    // 3. 综合分计算
    let face_bonus = if input.has_face && !input.has_closed_eye {
        let q = input.face_quality.filter(|v| v.is_finite()).unwrap_or(0.65).clamp(0.0, 1.0) * 100.0;
        let smile = if input.has_smile { 8.0 } else { 0.0 };
        (q + smile).min(100.0)
    } else {
        aesthetic_100
    };

    let mut score = match input.theme {
        PhotoTheme::Portrait => {
            0.42 * sharpness_score + 0.28 * face_bonus + 0.18 * aesthetic_100 + 0.12 * exposure_score
        }
        PhotoTheme::Landscape => {
            0.34 * sharpness_score + 0.36 * aesthetic_100 + 0.30 * exposure_score
        }
        PhotoTheme::Animal => {
            0.48 * sharpness_score + 0.32 * aesthetic_100 + 0.20 * exposure_score
        }
        PhotoTheme::Night => {
            0.45 * sharpness_score + 0.35 * aesthetic_100 + 0.20 * exposure_score
        }
        PhotoTheme::Food | PhotoTheme::General => {
            0.38 * sharpness_score + 0.37 * aesthetic_100 + 0.25 * exposure_score
        }
    };

    if input.is_raw {
        score = (score + 2.0).min(100.0);
    }
    score = finite(score, 0.0, 0.0, 100.0);

    // 4. 映射为 1~5 星 + 留用/废片标记（结合连拍组相对竞争）
    let (mut rating, mut pick_flag) = if hard_reject {
        (1, -1)
    } else if score >= 80.0 {
        (5, 1)
    } else if score >= 68.0 {
        (4, 1)
    } else if score >= 54.0 {
        (3, 0)
    } else if score >= 40.0 {
        (2, 0)
    } else {
        (1, -1)
    };

    if input.is_group_member && !hard_reject {
        if input.is_group_best {
            if rating < 4 {
                rating = 4;
            }
            if score >= 74.0 {
                rating = 5;
            }
            pick_flag = 1;
            reasons.push("连拍组最优".into());
        } else if rating > 1 {
            // 同组非最优连拍降一档（绝不将原本 1 星废片反向提拔为 2 星）
            rating = (rating - 1).clamp(1, 4);
            if pick_flag > 0 && rating <= 3 {
                pick_flag = 0;
            }
        }
    }

    // 补充正向可解释标签
    if !hard_reject {
        if sharpness_score >= 70.0 {
            reasons.push(if input.theme == PhotoTheme::Portrait {
                "主体锐利".into()
            } else {
                "合焦清晰".into()
            });
        }
        if input.has_face && !input.has_closed_eye && input.has_smile {
            reasons.push("表情自然".into());
        }
        if aesthetic_100 >= 75.0 {
            reasons.push("构图美学佳".into());
        }
    }
    if reasons.is_empty() {
        reasons.push(format!("{}题材", input.theme.display_label()));
    }
    reasons.truncate(3);

    CullingDecision {
        asset_id: input.asset_id,
        theme: input.theme,
        ai_rating: rating,
        pick_flag,
        quality_score: (score * 10.0).round() / 10.0,
        reasons,
    }
}

/// 计算标准 XMP Sidecar 文件路径（与原图同目录同名 `.xmp`，绝不修改原图）。
pub fn xmp_sidecar_path(asset_path: &Path) -> PathBuf {
    asset_path.with_extension("xmp")
}

/// 将 0~5 星级与留用/废片标记写入标准 Lightroom / Capture One 兼容 XMP Sidecar。
/// 若 `.xmp` 已存在，则原地安全更新 `xmp:Rating` 与 `xmp:Label`，保留其他后期调色参数。
pub fn write_xmp_sidecar(asset_path: &Path, rating: i32, pick_flag: i32) -> Result<PathBuf, String> {
    let rating_clamped = if pick_flag < 0 {
        -1
    } else {
        rating.clamp(0, 5)
    };
    let label = if pick_flag < 0 {
        "Red"
    } else if rating_clamped >= 5 {
        "Green"
    } else if rating_clamped == 4 {
        "Yellow"
    } else {
        ""
    };

    let sidecar = xmp_sidecar_path(asset_path);
    let content = if sidecar.exists() {
        let existing = std::fs::read_to_string(&sidecar)
            .map_err(|e| format!("读取已有 XMP 失败: {e}"))?;
        patch_existing_xmp(&existing, rating_clamped, label)
    } else {
        build_fresh_xmp(rating_clamped, label)
    };

    std::fs::write(&sidecar, content).map_err(|e| format!("写入 XMP 文件失败: {e}"))?;
    Ok(sidecar)
}

fn build_fresh_xmp(rating: i32, label: &str) -> String {
    let label_attr = if label.is_empty() {
        String::new()
    } else {
        format!("\n   xmp:Label=\"{label}\"")
    };
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="KuroBox Culling Engine">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
   xmlns:xmp="http://ns.adobe.com/xap/1.0/"
   xmp:Rating="{rating}"{label_attr}/>
 </rdf:RDF>
</x:xmpmeta>
"#
    )
}

fn patch_existing_xmp(existing: &str, rating: i32, label: &str) -> String {
    let mut out = replace_xml_attr(existing, "xmp:Rating", &rating.to_string());
    if !out.contains("xmp:Rating=") {
        if let Some(pos) = out.find("<rdf:Description") {
            if let Some(end) = out[pos..].find('>') {
                let insert_at = pos + end;
                let self_closing = out[..insert_at].ends_with('/');
                let real_pos = if self_closing { insert_at - 1 } else { insert_at };
                let ns = if out.contains("xmlns:xmp=") {
                    ""
                } else {
                    " xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\""
                };
                out.insert_str(real_pos, &format!("{ns} xmp:Rating=\"{rating}\""));
            }
        }
    }
    if label.is_empty() {
        out = remove_xml_attr(&out, "xmp:Label");
    } else if find_xml_attr_span(&out, "xmp:Label").is_some() {
        out = replace_xml_attr(&out, "xmp:Label", label);
    } else if let Some(pos) = out.find("xmp:Rating=") {
        out.insert_str(pos, &format!("xmp:Label=\"{label}\" "));
    }
    out
}

fn find_xml_attr_span(xml: &str, attr_name: &str) -> Option<(usize, usize, usize, char)> {
    for quote in ['"', '\''] {
        let needle = format!("{attr_name}={quote}");
        if let Some(start) = xml.find(&needle) {
            let val_start = start + needle.len();
            if let Some(val_end_rel) = xml[val_start..].find(quote) {
                return Some((start, val_start, val_start + val_end_rel, quote));
            }
        }
    }
    None
}

fn replace_xml_attr(xml: &str, attr_name: &str, new_val: &str) -> String {
    if let Some((_, val_start, val_end, _)) = find_xml_attr_span(xml, attr_name) {
        let mut res = String::with_capacity(xml.len() + new_val.len());
        res.push_str(&xml[..val_start]);
        res.push_str(new_val);
        res.push_str(&xml[val_end..]);
        return res;
    }
    xml.to_string()
}

fn remove_xml_attr(xml: &str, attr_name: &str) -> String {
    let Some((attr_start, _, val_end, _)) = find_xml_attr_span(xml, attr_name) else {
        return xml.to_string();
    };
    let mut cut_start = attr_start;
    let bytes = xml.as_bytes();
    while cut_start > 0 && matches!(bytes[cut_start - 1], b' ' | b'\t' | b'\n' | b'\r') {
        cut_start -= 1;
    }
    let mut res = String::with_capacity(xml.len());
    res.push_str(&xml[..cut_start]);
    res.push_str(&xml[val_end + 1..]);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_shallow_dof_keeps_high_subject_sharpness() {
        // 构造模拟 f/1.4 大光圈人像：背景全平滑虚化，仅中心 1/3 区域有清晰高对比纹理
        let mut img = image::RgbImage::from_pixel(300, 300, image::Rgb([110, 120, 130]));
        for y in 110..190 {
            for x in 110..190 {
                let v = if (x + y) % 2 == 0 { 220 } else { 40 };
                img.put_pixel(x, y, image::Rgb([v, v, v]));
            }
        }
        let metrics = analyze_optical_metrics(&DynamicImage::ImageRgb8(img));
        assert!(
            metrics.subject_sharpness > 60.0,
            "subject_sharpness should stay high on shallow DoF portrait, got {}",
            metrics.subject_sharpness
        );
        assert!(metrics.subject_sharpness > metrics.global_sharpness + 15.0);
    }

    #[test]
    fn closed_eye_portrait_is_rejected_and_night_tolerates_dark_bg() {
        let closed_eye = evaluate_culling(&CullingInput {
            asset_id: 1,
            theme: PhotoTheme::Portrait,
            subject_sharpness: 82.0,
            global_sharpness: 30.0,
            highlight_clip_pct: 1.0,
            shadow_clip_pct: 5.0,
            aesthetic_score: Some(0.6),
            overall_score: Some(80.0),
            has_face: true,
            face_quality: Some(0.8),
            has_closed_eye: true,
            has_smile: false,
            is_utility: false,
            is_raw: true,
            is_group_member: false,
            is_group_best: false,
        });
        assert_eq!(closed_eye.pick_flag, -1);
        assert_eq!(closed_eye.ai_rating, 1);
        assert!(closed_eye.reasons.iter().any(|r| r.contains("闭眼")));

        let night = evaluate_culling(&CullingInput {
            asset_id: 2,
            theme: PhotoTheme::Night,
            subject_sharpness: 76.0,
            global_sharpness: 40.0,
            highlight_clip_pct: 2.0,
            shadow_clip_pct: 68.0, // 夜景暗部占比高，但不应误判为废片
            aesthetic_score: Some(0.55),
            overall_score: Some(78.0),
            has_face: false,
            face_quality: None,
            has_closed_eye: false,
            has_smile: false,
            is_utility: false,
            is_raw: true,
            is_group_member: false,
            is_group_best: false,
        });
        assert!(night.pick_flag >= 0);
        assert!(night.ai_rating >= 4);
    }

    #[test]
    fn xmp_sidecar_writes_and_preserves_existing_develop_settings() {
        let dir = tempfile::tempdir().unwrap();
        let raw_path = dir.path().join("DSC00123.ARW");
        std::fs::write(&raw_path, b"dummy").unwrap();

        let sidecar = write_xmp_sidecar(&raw_path, 5, 1).unwrap();
        let text1 = std::fs::read_to_string(&sidecar).unwrap();
        assert!(text1.contains("xmp:Rating=\"5\""));
        assert!(text1.contains("xmp:Label=\"Green\""));

        // 模拟 Lightroom 已写入调色参数后，再由 KuroBox 更新为 4 星
        let lr_xmp = text1.replace("xmp:Rating=\"5\"", "crs:Exposure2012=\"+0.50\" xmp:Rating=\"5\"");
        std::fs::write(&sidecar, lr_xmp).unwrap();

        write_xmp_sidecar(&raw_path, 4, 1).unwrap();
        let text2 = std::fs::read_to_string(&sidecar).unwrap();
        assert!(text2.contains("crs:Exposure2012=\"+0.50\""));
        assert!(text2.contains("xmp:Rating=\"4\""));
        assert!(text2.contains("xmp:Label=\"Yellow\""));
    }
}
