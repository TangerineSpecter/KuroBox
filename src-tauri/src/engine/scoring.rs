use crate::db::repository::{SUBTYPE_FAVORITE, SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW};

#[derive(Debug, Clone)]
pub struct ScoringCandidate {
    pub asset_id: i64,
    pub file_size: i64,
    pub width: i32,
    pub height: i32,
    pub format_ext: String,
    pub media_subtypes: u32,
    pub aesthetic_score: Option<f32>, // Vision [-1, 1]
    pub blur_score: Option<f32>,      // [0, 100]
    pub exposure_score: Option<f32>,  // [0, 100]
    pub has_face: bool,
    pub face_quality: Option<f32>,    // [0, 1]
    pub has_closed_eye: bool,
    pub has_smile: bool,
}

#[derive(Debug, Clone)]
pub struct ScoredCandidate {
    pub asset_id: i64,
    pub score: f32,
    pub is_recommended: bool,
    pub reason_tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SingleAssetScoreInput<'a> {
    pub width: i32,
    pub height: i32,
    pub format_ext: &'a str,
    pub media_subtypes: u32,
    pub aesthetic_score: Option<f32>,
    pub blur_score: Option<f32>,
    pub exposure_score: Option<f32>,
    pub has_face: bool,
    pub face_quality: Option<f32>,
    pub has_closed_eye: bool,
    pub has_smile: bool,
    pub is_utility: bool,
}

#[inline]
fn sanitize_opt(opt: Option<f32>, default: f32, lo: f32, hi: f32) -> f32 {
    opt.filter(|v| v.is_finite()).unwrap_or(default).clamp(lo, hi)
}

fn compute_score_internal(input: &SingleAssetScoreInput<'_>, px_ratio: f32) -> f32 {
    let blur = sanitize_opt(input.blur_score, 55.0, 0.0, 100.0);
    let exposure = sanitize_opt(input.exposure_score, 75.0, 0.0, 100.0);
    let q_i = blur * 0.72 + exposure * 0.28;

    let f_i = if input.has_face {
        let base = sanitize_opt(input.face_quality, 0.6, 0.0, 1.0) * 85.0;
        let smile_bonus = if input.has_smile { 15.0 } else { 0.0 };
        (base + smile_bonus).min(100.0)
    } else {
        0.0
    };

    let mut m_i = 40.0f32;
    if input.media_subtypes & SUBTYPE_FAVORITE != 0 {
        m_i += 15.0;
    }
    if input.media_subtypes & SUBTYPE_RAW != 0
        || matches!(input.format_ext, "heic" | "heif" | "dng" | "arw" | "cr3")
    {
        m_i += 10.0;
    }
    if input.media_subtypes & SUBTYPE_LIVE_PHOTO != 0 {
        m_i += 5.0;
    }
    let safe_px_ratio = if px_ratio.is_finite() { px_ratio.clamp(0.0, 1.0) } else { 0.0 };
    m_i += safe_px_ratio * 20.0;
    let m_i = m_i.min(100.0);

    let raw_score = match input.aesthetic_score.filter(|v| v.is_finite()) {
        Some(raw) => {
            let a_i = ((raw + 1.0) * 50.0).clamp(0.0, 100.0);
            if input.has_face {
                0.25 * a_i + 0.40 * f_i + 0.25 * q_i + 0.10 * m_i
            } else {
                0.50 * a_i + 0.35 * q_i + 0.15 * m_i
            }
        }
        None => {
            if input.has_face {
                0.45 * f_i + 0.40 * q_i + 0.15 * m_i
            } else {
                0.75 * q_i + 0.25 * m_i
            }
        }
    };

    let mut penalty = 0.0f32;
    if input.has_closed_eye {
        penalty += 35.0;
    }
    if blur < 18.0 {
        penalty += 30.0;
    }
    if input.is_utility {
        penalty += 18.0;
    }

    let final_score = if raw_score.is_finite() {
        (raw_score - penalty).clamp(0.0, 100.0)
    } else {
        0.0
    };
    (final_score * 10.0).round() / 10.0
}

/// 单张图片的 0~100 综合评分（融合 Apple Vision 美学分、清晰度/曝光、人脸质量与元数据）。
pub fn compute_asset_overall_score(input: &SingleAssetScoreInput<'_>) -> f32 {
    let pixels = (input.width.max(0) as i64) * (input.height.max(0) as i64);
    let px_ratio = if pixels > 0 {
        (pixels as f32 / 12_000_000.0).clamp(0.25, 1.0)
    } else {
        0.5
    };
    compute_score_internal(input, px_ratio)
}

/// 连拍与相似组“最优照片”归一化打分引擎（对齐架构方案 5.2 节公式）：
/// S_i = w_a * A_i + w_f * F_i + w_q * Q_i + w_m * M_i - P_penalty
pub fn score_group_candidates(candidates: &[ScoringCandidate]) -> Vec<ScoredCandidate> {
    if candidates.is_empty() {
        return Vec::new();
    }

    let max_pixels = candidates
        .iter()
        .map(|c| (c.width.max(0) as i64) * (c.height.max(0) as i64))
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let max_blur = candidates
        .iter()
        .filter_map(|c| c.blur_score.filter(|v| v.is_finite()))
        .fold(0.0f32, f32::max);

    let max_aesthetic = candidates
        .iter()
        .filter_map(|c| c.aesthetic_score.filter(|v| v.is_finite()))
        .fold(f32::NEG_INFINITY, f32::max);

    let mut scored: Vec<ScoredCandidate> = candidates
        .iter()
        .map(|c| {
            let px_ratio = (((c.width.max(0) as i64) * (c.height.max(0) as i64)) as f32
                / max_pixels)
                .clamp(0.0, 1.0);
            let final_score = compute_score_internal(
                &SingleAssetScoreInput {
                    width: c.width,
                    height: c.height,
                    format_ext: c.format_ext.as_str(),
                    media_subtypes: c.media_subtypes,
                    aesthetic_score: c.aesthetic_score,
                    blur_score: c.blur_score,
                    exposure_score: c.exposure_score,
                    has_face: c.has_face,
                    face_quality: c.face_quality,
                    has_closed_eye: c.has_closed_eye,
                    has_smile: c.has_smile,
                    is_utility: false,
                },
                px_ratio,
            );

            // 可解释标签（最多透出 2 个高置信标签）
            let mut tags = Vec::new();
            if c.media_subtypes & SUBTYPE_FAVORITE != 0 {
                tags.push("已收藏".to_string());
            }
            if c.has_face && !c.has_closed_eye {
                tags.push("无人闭眼".to_string());
            }
            if let Some(b) = c.blur_score {
                if max_blur > 0.0 && (max_blur - b).abs() < 1.0 {
                    tags.push("最清晰".to_string());
                }
            }
            if let Some(a) = c.aesthetic_score {
                if max_aesthetic.is_finite() && (max_aesthetic - a).abs() < 0.02 {
                    tags.push("美学最佳".to_string());
                }
            }
            if matches!(c.format_ext.as_str(), "heic" | "dng" | "arw" | "cr3")
                || c.media_subtypes & SUBTYPE_RAW != 0
            {
                tags.push("原图画质".to_string());
            }
            if px_ratio >= 0.99 && candidates.len() > 1 {
                tags.push("高分辨率".to_string());
            }
            tags.truncate(2);

            ScoredCandidate {
                asset_id: c.asset_id,
                score: final_score,
                is_recommended: false,
                reason_tags: tags,
            }
        })
        .collect();

    if let Some((best_idx, _)) = scored
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.score.total_cmp(&b.score))
    {
        scored[best_idx].is_recommended = true;
        if scored[best_idx].reason_tags.is_empty() {
            scored[best_idx].reason_tags.push("综合最佳".to_string());
        }
    }

    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_open_eyes_and_sharp_photo_in_portrait_group() {
        let candidates = vec![
            ScoringCandidate {
                asset_id: 1,
                file_size: 4_000_000,
                width: 4032,
                height: 3024,
                format_ext: "heic".into(),
                media_subtypes: 0,
                aesthetic_score: Some(0.6),
                blur_score: Some(85.0),
                exposure_score: Some(90.0),
                has_face: true,
                face_quality: Some(0.85),
                has_closed_eye: false,
                has_smile: true,
            },
            ScoringCandidate {
                asset_id: 2,
                file_size: 4_000_000,
                width: 4032,
                height: 3024,
                format_ext: "heic".into(),
                media_subtypes: 0,
                aesthetic_score: Some(0.7),
                blur_score: Some(82.0),
                exposure_score: Some(88.0),
                has_face: true,
                face_quality: Some(0.85),
                has_closed_eye: true,
                has_smile: true,
            },
        ];

        let scored = score_group_candidates(&candidates);
        assert!(scored[0].is_recommended);
        assert!(!scored[1].is_recommended);
        assert!(scored[0].score > scored[1].score + 20.0);
        assert!(scored[0].reason_tags.contains(&"无人闭眼".to_string()));
    }

    #[test]
    fn overall_score_separates_aesthetic_masterpiece_from_blurry_utility() {
        let high = compute_asset_overall_score(&SingleAssetScoreInput {
            width: 4032,
            height: 3024,
            format_ext: "heic",
            media_subtypes: SUBTYPE_FAVORITE,
            aesthetic_score: Some(0.82),
            blur_score: Some(88.0),
            exposure_score: Some(92.0),
            has_face: false,
            face_quality: None,
            has_closed_eye: false,
            has_smile: false,
            is_utility: false,
        });
        let low = compute_asset_overall_score(&SingleAssetScoreInput {
            width: 640,
            height: 480,
            format_ext: "png",
            media_subtypes: 0,
            aesthetic_score: Some(-0.7),
            blur_score: Some(12.0),
            exposure_score: Some(40.0),
            has_face: false,
            face_quality: None,
            has_closed_eye: false,
            has_smile: false,
            is_utility: true,
        });
        assert!(high >= 85.0 && high <= 100.0);
        assert!(low >= 0.0 && low <= 20.0);
    }
}

