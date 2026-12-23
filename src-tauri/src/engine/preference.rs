use crate::db::repository::{
    MediaAssetDto, SUBTYPE_FAVORITE, SUBTYPE_LIVE_PHOTO, SUBTYPE_RAW, SUBTYPE_SCREENSHOT,
    SUBTYPE_SCREEN_RECORDING,
};
use crate::db::Database;
use crate::ffi::swift_bridge::VisionLabel;
use chrono::Utc;
use half::f16;
use rusqlite::{params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MODEL_SETTINGS_KEY: &str = "cleanup_pref_model_v1";
const DENSE_DIM: usize = 18;
const KNN_DIM: usize = 4;
const TOTAL_DIM: usize = DENSE_DIM + KNN_DIM;
const MAX_FEEDBACK_POOL: usize = 2000;
const KNN_K: usize = 5;
const TIME_DECAY_DAYS: f32 = 180.0;
const RECALIBRATE_INTERVAL: u64 = 20;
const SPARSE_MIN_SAMPLES: u64 = 20;
const SPARSE_MIN_LABEL_FREQ: u32 = 2;

/// 索引与名称一一对应，用于可解释理由生成
const FEATURE_LABELS: [&str; TOTAL_DIM] = [
    "画面清晰度",     // 0: blur_norm
    "画面偏糊",       // 1: blur_low_flag
    "画面观感",       // 2: aesthetic_norm
    "曝光均衡度",     // 3: exposure_norm
    "综合评分",       // 4: overall_norm
    "Vision已分析",   // 5: has_vision_flag
    "含有人像",       // 6: has_face
    "人像质量",       // 7: face_quality
    "疑似闭眼",       // 8: has_closed_eye
    "微笑瞬间",       // 9: has_smile
    "废片规则命中",   // 10: is_utility
    "含二维码",       // 11: has_barcode
    "文字截图",       // 12: ocr_len_log
    "系统截图",       // 13: is_screenshot
    "已收藏保护",     // 14: is_favorite
    "原图/实况",      // 15: is_raw_or_live
    "体积较大",       // 16: file_size_log
    "陈年旧图",       // 17: age_days_log
    "与已删图极相似", // 18: sim_del_top1
    "与已删图风格近", // 19: sim_del_top5
    "与保留图相似",   // 20: sim_keep_top1
    "内容偏向清理",   // 21: sim_margin
];

/// 根据累计保留次数计算指数退避冷却天数：30 天 -> 90 天 -> 365 天
pub fn cooldown_days_for_keep_count(keep_count: i32) -> i64 {
    match keep_count {
        ..=0 => 0,
        1 => 30,
        2 => 90,
        _ => 365,
    }
}

/// 先验锚定权重 w0（对齐 scoring.rs / utility.rs 经验，冷启动即具备合理排序）
fn prior_weights() -> [f32; TOTAL_DIM] {
    [
        -0.55, // 0: blur_norm (越高越清晰 -> 越偏向保留)
        1.45,  // 1: blur_low_flag (严重模糊 -> 强偏向删除)
        -0.95, // 2: aesthetic_norm (高美学 -> 偏向保留)
        -0.25, // 3: exposure_norm
        -0.85, // 4: overall_norm
        0.0,   // 5: has_vision_flag
        -0.30, // 6: has_face
        -0.35, // 7: face_quality
        1.55,  // 8: has_closed_eye (闭眼 -> 强偏向删除)
        -0.45, // 9: has_smile
        1.10,  // 10: is_utility
        0.65,  // 11: has_barcode
        0.25,  // 12: ocr_len_log
        0.65,  // 13: is_screenshot
        -1.80, // 14: is_favorite (收藏 -> 强保护)
        -0.40, // 15: is_raw_or_live
        0.15,  // 16: file_size_log
        0.20,  // 17: age_days_log
        0.55,  // 18: sim_del_top1
        1.15,  // 19: sim_del_top5
        -0.95, // 20: sim_keep_top1
        1.85,  // 21: sim_margin
    ]
}

const PRIOR_BIAS: f32 = -0.35;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceModelState {
    pub version: u32,
    pub sample_keep: u64,
    pub sample_delete: u64,
    pub bias: f32,
    pub weights: Vec<f32>,
    pub sparse_weights: HashMap<String, f32>,
    pub sparse_counts: HashMap<String, u32>,
    pub updated_at: i64,
}

impl Default for PreferenceModelState {
    fn default() -> Self {
        Self {
            version: 1,
            sample_keep: 0,
            sample_delete: 0,
            bias: PRIOR_BIAS,
            weights: prior_weights().to_vec(),
            sparse_weights: HashMap::new(),
            sparse_counts: HashMap::new(),
            updated_at: Utc::now().timestamp(),
        }
    }
}

impl PreferenceModelState {
    fn ensure_dim(&mut self) {
        let prior = prior_weights();
        if self.weights.len() != TOTAL_DIM {
            self.weights = prior.to_vec();
            self.bias = PRIOR_BIAS;
        }
    }

    pub fn total_samples(&self) -> u64 {
        self.sample_keep + self.sample_delete
    }

    pub fn stage_label(&self) -> &'static str {
        let total = self.total_samples();
        if total < 10 {
            "冷启动规则"
        } else if total < 40 {
            "融合学习中"
        } else {
            "个性化生效"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceModelStatsDto {
    pub stage: String,
    pub sample_keep: u64,
    pub sample_delete: u64,
    pub total_samples: u64,
    pub locked_count: i64,
    pub cooling_count: i64,
    pub top_delete_signals: Vec<String>,
    pub top_keep_signals: Vec<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
struct CandidateRaw {
    dto: MediaAssetDto,
    exposure_score: Option<f32>,
    has_face: bool,
    face_quality: Option<f32>,
    has_closed_eye: bool,
    has_smile: bool,
    has_barcode: bool,
    top_labels_json: Option<String>,
    group_id: Option<i64>,
    vec_space: Option<String>,
    vec_f32: Option<Vec<f32>>,
}

#[derive(Debug, Clone)]
struct FeedbackPoolItem {
    is_delete: bool,
    vec_space: String,
    vec: Vec<f32>,
    decay: f32,
}

#[derive(Debug, Clone, Copy)]
struct PoolItemRef<'a> {
    is_delete: bool,
    vec_space: &'a str,
    vec: &'a [f32],
    decay: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct KnnSignals {
    sim_del_top1: f32,
    sim_del_top5: f32,
    sim_keep_top1: f32,
    sim_margin: f32,
    del_neighbor_count: usize,
}

fn sigmoid(z: f32) -> f32 {
    1.0 / (1.0 + (-z.clamp(-18.0, 18.0)).exp())
}

fn pack_dense(features: &[f32; DENSE_DIM]) -> Vec<u8> {
    let mut out = Vec::with_capacity(DENSE_DIM * 4);
    for &v in features {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn unpack_dense(blob: &[u8]) -> [f32; DENSE_DIM] {
    let mut out = [0.0f32; DENSE_DIM];
    for (dst, chunk) in out.iter_mut().zip(blob.chunks_exact(4)) {
        *dst = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    out
}

fn unpack_vec(space: &str, blob: &[u8]) -> Option<Vec<f32>> {
    if blob.is_empty() {
        return None;
    }
    let mut vec: Vec<f32> = if space == "siglip2" {
        blob.chunks_exact(2)
            .map(|c| f16::from_le_bytes([c[0], c[1]]).to_f32())
            .collect()
    } else {
        blob.chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    };
    let norm = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for x in &mut vec {
            *x /= norm;
        }
        Some(vec)
    } else {
        None
    }
}

fn cosine_unit(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>()
}

fn extract_dense_features(raw: &CandidateRaw, now_ts: i64) -> [f32; DENSE_DIM] {
    let dto = &raw.dto;
    let has_vision = dto.aesthetic_score.is_some() || dto.blur_score.is_some();

    let blur_norm = dto
        .blur_score
        .map(|b| (b.clamp(0.0, 100.0) - 50.0) / 50.0)
        .unwrap_or(0.0);
    let blur_low_flag = if dto.blur_score.is_some_and(|b| b < 22.0)
        || dto.utility_category.as_deref() == Some("blurry")
    {
        1.0
    } else {
        0.0
    };
    let aesthetic_norm = dto.aesthetic_score.map(|a| a.clamp(-1.0, 1.0)).unwrap_or(0.0);
    let exposure_norm = raw
        .exposure_score
        .map(|e| (e.clamp(0.0, 100.0) - 65.0) / 35.0)
        .unwrap_or(0.0);
    let overall_norm = dto
        .overall_score
        .map(|s| (s.clamp(0.0, 100.0) - 60.0) / 40.0)
        .unwrap_or(0.0);

    let ocr_len = dto
        .ocr_summary
        .as_deref()
        .map(|s| s.chars().filter(|c| !c.is_whitespace()).count())
        .unwrap_or(0);
    let ocr_len_log = ((ocr_len as f32 + 1.0).ln() / 4.5).clamp(0.0, 1.0);

    let is_screenshot = if (dto.media_subtypes & (SUBTYPE_SCREENSHOT | SUBTYPE_SCREEN_RECORDING)) != 0 {
        1.0
    } else {
        0.0
    };
    let is_favorite = if (dto.media_subtypes & SUBTYPE_FAVORITE) != 0 {
        1.0
    } else {
        0.0
    };
    let is_raw_or_live = if (dto.media_subtypes & (SUBTYPE_RAW | SUBTYPE_LIVE_PHOTO)) != 0 {
        1.0
    } else {
        0.0
    };

    let size_mb = (dto.file_size.max(1) as f32) / (1024.0 * 1024.0);
    let file_size_log = ((size_mb + 1.0).ln() / 5.0).clamp(0.0, 1.0);

    let age_days = if dto.taken_at > 0 && now_ts > dto.taken_at {
        ((now_ts - dto.taken_at) as f32) / 86400.0
    } else {
        0.0
    };
    let age_days_log = ((age_days + 1.0).ln() / 7.0).clamp(0.0, 1.0);

    [
        blur_norm,
        blur_low_flag,
        aesthetic_norm,
        exposure_norm,
        overall_norm,
        if has_vision { 1.0 } else { 0.0 },
        if raw.has_face { 1.0 } else { 0.0 },
        raw.face_quality.unwrap_or(0.0).clamp(0.0, 1.0),
        if raw.has_closed_eye { 1.0 } else { 0.0 },
        if raw.has_smile { 1.0 } else { 0.0 },
        if dto.is_utility { 1.0 } else { 0.0 },
        if raw.has_barcode { 1.0 } else { 0.0 },
        ocr_len_log,
        is_screenshot,
        is_favorite,
        is_raw_or_live,
        file_size_log,
        age_days_log,
    ]
}

fn extract_sparse_labels(raw: &CandidateRaw) -> Vec<String> {
    let mut set = HashSet::new();
    for tag in &raw.dto.content_tags {
        if !tag.is_empty() {
            set.insert(format!("tag:{tag}"));
        }
    }
    if let Some(json) = raw.top_labels_json.as_deref() {
        if let Ok(labels) = serde_json::from_str::<Vec<VisionLabel>>(json) {
            for label in labels.into_iter().filter(|l| l.confidence >= 0.30).take(8) {
                if !label.identifier.is_empty() {
                    set.insert(format!("vl:{}", label.identifier));
                }
            }
        }
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort();
    out
}

fn compute_knn_signals(
    vec_space: Option<&str>,
    vec: Option<&[f32]>,
    pool: &[PoolItemRef<'_>],
    skip_idx: Option<usize>,
) -> KnnSignals {
    let (Some(space), Some(v)) = (vec_space, vec) else {
        return KnnSignals::default();
    };
    let mut del_sims: Vec<(f32, f32)> = Vec::new();
    let mut keep_sims: Vec<(f32, f32)> = Vec::new();

    for (idx, item) in pool.iter().enumerate() {
        if skip_idx == Some(idx) || item.vec_space != space {
            continue;
        }
        let sim = cosine_unit(v, item.vec).clamp(0.0, 1.0);
        if sim < 0.25 {
            continue;
        }
        if item.is_delete {
            del_sims.push((sim, item.decay));
        } else {
            keep_sims.push((sim, item.decay));
        }
    }

    del_sims.sort_by(|a, b| b.0.total_cmp(&a.0));
    keep_sims.sort_by(|a, b| b.0.total_cmp(&a.0));

    let avg_top_k = |list: &[(f32, f32)]| -> (f32, f32, usize) {
        if list.is_empty() {
            return (0.0, 0.0, 0);
        }
        let top1 = list[0].0;
        let k = list.len().min(KNN_K);
        let mut num = 0.0f32;
        let mut den = 0.0f32;
        let mut strong = 0usize;
        for &(s, w) in &list[..k] {
            num += s * w;
            den += w;
            if s >= 0.72 {
                strong += 1;
            }
        }
        let smoothed_den = den + (KNN_K - k) as f32 * 0.6;
        let mean = if smoothed_den > 1e-6 {
            num / smoothed_den
        } else {
            0.0
        };
        (top1, mean, strong)
    };

    let (sim_del_top1, sim_del_top5, del_neighbor_count) = avg_top_k(&del_sims);
    let (sim_keep_top1, sim_keep_top5, _) = avg_top_k(&keep_sims);

    KnnSignals {
        sim_del_top1,
        sim_del_top5,
        sim_keep_top1,
        sim_margin: (sim_del_top5 - sim_keep_top5).clamp(-1.0, 1.0),
        del_neighbor_count,
    }
}

fn combine_features(dense: &[f32; DENSE_DIM], knn: KnnSignals) -> [f32; TOTAL_DIM] {
    let mut full = [0.0f32; TOTAL_DIM];
    full[..DENSE_DIM].copy_from_slice(dense);
    full[DENSE_DIM] = knn.sim_del_top1;
    full[DENSE_DIM + 1] = knn.sim_del_top5;
    full[DENSE_DIM + 2] = knn.sim_keep_top1;
    full[DENSE_DIM + 3] = knn.sim_margin;
    full
}

fn predict_logit(
    model: &PreferenceModelState,
    full: &[f32; TOTAL_DIM],
    sparse_labels: &[String],
) -> f32 {
    let mut z = model.bias;
    for (w, x) in model.weights.iter().zip(full.iter()) {
        z += w * x;
    }
    if model.total_samples() >= SPARSE_MIN_SAMPLES {
        for lbl in sparse_labels {
            if model.sparse_counts.get(lbl).copied().unwrap_or(0) >= SPARSE_MIN_LABEL_FREQ {
                if let Some(&w) = model.sparse_weights.get(lbl) {
                    z += w;
                }
            }
        }
    }
    z
}

fn sgd_step(
    model: &mut PreferenceModelState,
    full: &[f32; TOTAL_DIM],
    sparse_labels: &[String],
    is_delete: bool,
    lr: f32,
    sample_weight: f32,
) {
    let prior = prior_weights();
    let y = if is_delete { 1.0f32 } else { 0.0f32 };
    let p = sigmoid(predict_logit(model, full, sparse_labels));

    // 动态类别平衡权重，防止“保留远多于删除”导致模型退化
    let keeps = (model.sample_keep as f32).max(1.0);
    let dels = (model.sample_delete as f32).max(1.0);
    let class_weight = if is_delete {
        (keeps / dels).sqrt().clamp(0.65, 2.2)
    } else {
        (dels / keeps).sqrt().clamp(0.65, 2.2)
    };

    let err = (p - y) * class_weight * sample_weight;
    let l2_dense = 0.04f32;
    let l2_sparse = 0.12f32;

    model.bias -= lr * (err + l2_dense * (model.bias - PRIOR_BIAS));
    for i in 0..TOTAL_DIM {
        let grad = err * full[i] + l2_dense * (model.weights[i] - prior[i]);
        model.weights[i] = (model.weights[i] - lr * grad).clamp(-5.0, 5.0);
    }

    if model.total_samples() >= SPARSE_MIN_SAMPLES {
        for lbl in sparse_labels {
            if model.sparse_counts.get(lbl).copied().unwrap_or(0) >= SPARSE_MIN_LABEL_FREQ {
                let entry = model.sparse_weights.entry(lbl.clone()).or_insert(0.0);
                let grad = err + l2_sparse * (*entry);
                *entry = (*entry - lr * 0.6 * grad).clamp(-2.5, 2.5);
            }
        }
    }
}

fn build_reasons(
    model: &PreferenceModelState,
    full: &[f32; TOTAL_DIM],
    knn: KnnSignals,
    mode: &str,
) -> Vec<String> {
    let mut positive_contribs: Vec<(usize, f32)> = Vec::new();
    let mut negative_contribs: Vec<(usize, f32)> = Vec::new();

    for i in 0..TOTAL_DIM {
        // 跳过不适合直接展示的辅助项
        if matches!(i, 5 | 6 | 7 | 18 | 20) {
            continue;
        }
        let contrib = model.weights[i] * full[i];
        if contrib > 0.25 {
            positive_contribs.push((i, contrib));
        } else if contrib < -0.35 {
            negative_contribs.push((i, contrib));
        }
    }
    positive_contribs.sort_by(|a, b| b.1.total_cmp(&a.1));
    negative_contribs.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut reasons = Vec::new();
    if mode == "boundary" && !negative_contribs.is_empty() && !positive_contribs.is_empty() {
        let pos_name = reason_label(positive_contribs[0].0, knn);
        reasons.push(format!("犹豫项 · {pos_name}"));
        return reasons;
    }

    for (idx, _) in positive_contribs.into_iter().take(2) {
        let text = reason_label(idx, knn);
        if !reasons.contains(&text) {
            reasons.push(text);
        }
    }

    if reasons.is_empty() {
        if knn.del_neighbor_count >= 2 {
            reasons.push(format!("与已删的 {} 张图画面相似", knn.del_neighbor_count));
        } else if mode == "explore" {
            reasons.push("随机探索".into());
        } else {
            reasons.push("综合建议复核".into());
        }
    }

    reasons
}

fn reason_label(idx: usize, knn: KnnSignals) -> String {
    match idx {
        0 => "清晰度偏低".into(),
        2 => "观感评分偏低".into(),
        3 => "曝光异常".into(),
        4 => "综合分偏低".into(),
        19 | 21 if knn.del_neighbor_count > 0 => {
            format!("与已删的 {} 张图相似", knn.del_neighbor_count)
        }
        19 | 21 => "风格偏向历史清理".into(),
        _ => FEATURE_LABELS[idx].to_string(),
    }
}

pub fn load_model(db: &Database) -> PreferenceModelState {
    let mut state = db
        .get_setting(MODEL_SETTINGS_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str::<PreferenceModelState>(&json).ok())
        .unwrap_or_default();
    state.ensure_dim();
    state
}

fn save_model(db: &Database, state: &PreferenceModelState) -> Result<(), String> {
    let json = serde_json::to_string(state).map_err(|e| e.to_string())?;
    db.set_setting(MODEL_SETTINGS_KEY, &json)
}

fn load_feedback_pool(db: &Database, now_ts: i64) -> Result<Vec<FeedbackPoolItem>, String> {
    db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT action, vec_space, vec_blob, created_at
             FROM preference_feedback
             WHERE action IN ('keep', 'delete')
               AND vec_space IS NOT NULL
               AND vec_blob IS NOT NULL
             ORDER BY created_at DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([MAX_FEEDBACK_POOL as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Vec<u8>>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (action, space, blob, created_at) = row?;
            if let Some(vec) = unpack_vec(&space, &blob) {
                let age_days = ((now_ts - created_at).max(0) as f32) / 86400.0;
                let decay = (-age_days / TIME_DECAY_DAYS).exp().clamp(0.15, 1.0);
                out.push(FeedbackPoolItem {
                    is_delete: action == "delete",
                    vec_space: space,
                    vec,
                    decay,
                });
            }
        }
        Ok(out)
    })
}

fn load_candidate_raw_by_ids(
    db: &Database,
    asset_ids: &[i64],
) -> Result<Vec<(CandidateRaw, Option<Vec<u8>>)>, String> {
    if asset_ids.is_empty() {
        return Ok(Vec::new());
    }
    db.with_conn(|conn| {
        let mut out = Vec::with_capacity(asset_ids.len());
        let mut stmt = conn.prepare(
            "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                    a.media_type, a.is_cloud_only, a.file_size, a.duration,
                    COALESCE(a.taken_at, a.mtime), a.width, a.height,
                    a.media_subtypes, a.scan_stage, a.reviewed,
                    an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                    an.utility_category, an.utility_reason, an.ocr_summary,
                    an.overall_score,
                    COALESCE(a.keep_count, 0), a.cooldown_until, COALESCE(a.is_locked, 0),
                    an.exposure_score, COALESCE(an.has_face, 0), an.face_quality,
                    COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
                    COALESCE(an.has_barcode, 0), an.top_labels,
                    (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS content_tags,
                    (SELECT g.group_id FROM asset_groups g WHERE g.asset_id = a.id LIMIT 1) AS group_id,
                    sv.embedding,
                    an.feature_vec
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             LEFT JOIN semantic_vectors sv ON sv.asset_id = a.id
             WHERE a.id = ?1",
        )?;
        for &id in asset_ids {
            if let Ok(item) = stmt.query_row(params![id], map_candidate_row) {
                out.push(item);
            }
        }
        Ok(out)
    })
}

fn map_candidate_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(CandidateRaw, Option<Vec<u8>>)> {
    let id: i64 = row.get(0)?;
    let content_tags: Vec<String> = row
        .get::<_, Option<String>>(33)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let siglip_blob: Option<Vec<u8>> = row.get(35)?;
    let vision_blob: Option<Vec<u8>> = row.get(36)?;
    let (vec_space, raw_blob) = if let Some(b) = siglip_blob.filter(|b| !b.is_empty()) {
        (Some("siglip2".to_string()), Some(b))
    } else if let Some(b) = vision_blob.filter(|b| !b.is_empty()) {
        (Some("vision_fp".to_string()), Some(b))
    } else {
        (None, None)
    };
    let vec_f32 = match (vec_space.as_deref(), raw_blob.as_deref()) {
        (Some(sp), Some(bl)) => unpack_vec(sp, bl),
        _ => None,
    };

    let dto = MediaAssetDto {
        id,
        source_type: row.get(1)?,
        source_root: row.get(2)?,
        external_id: row.get(3)?,
        filename: row.get(4)?,
        format_ext: row.get(5)?,
        media_type: row.get(6)?,
        is_cloud_only: row.get::<_, i32>(7)? != 0,
        file_size: row.get(8)?,
        duration: row.get(9)?,
        taken_at: row.get(10)?,
        width: row.get(11)?,
        height: row.get(12)?,
        media_subtypes: row.get::<_, i64>(13)? as u32,
        scan_stage: row.get(14)?,
        reviewed: row.get::<_, i32>(15)? != 0,
        keep_count: row.get(23)?,
        cooldown_until: row.get(24)?,
        is_locked: row.get::<_, i32>(25)? != 0,
        aesthetic_score: row.get(16)?,
        blur_score: row.get(17)?,
        overall_score: row.get(22)?,
        is_utility: row.get::<_, i32>(18)? != 0,
        utility_category: row.get(19)?,
        utility_reason: row.get(20)?,
        ocr_summary: row.get(21)?,
        content_tags,
        thumb_url: crate::protocol::thumb::thumb_url(id),
        recommend_score: None,
        recommend_reasons: None,
        recommend_mode: None,
    };

    let raw = CandidateRaw {
        dto,
        exposure_score: row.get(26)?,
        has_face: row.get::<_, i32>(27)? != 0,
        face_quality: row.get(28)?,
        has_closed_eye: row.get::<_, i32>(29)? != 0,
        has_smile: row.get::<_, i32>(30)? != 0,
        has_barcode: row.get::<_, i32>(31)? != 0,
        top_labels_json: row.get(32)?,
        group_id: row.get(34)?,
        vec_space,
        vec_f32,
    };
    Ok((raw, raw_blob))
}

/// 记录用户行为反馈（必须在 mark_assets_deleted 之前调用，确保能抓取到 semantic_vectors 快照）
pub fn record_feedback(
    db: &Database,
    asset_ids: &[i64],
    action: &str,
    source_view: &str,
) -> Result<(), String> {
    if asset_ids.is_empty() || !matches!(action, "keep" | "delete") {
        return Ok(());
    }
    let now = Utc::now().timestamp();
    let is_delete = action == "delete";
    let items = load_candidate_raw_by_ids(db, asset_ids)?;
    if items.is_empty() {
        return Ok(());
    }

    let pool = load_feedback_pool(db, now)?;
    let pool_refs: Vec<PoolItemRef<'_>> = pool
        .iter()
        .map(|item| PoolItemRef {
            is_delete: item.is_delete,
            vec_space: &item.vec_space,
            vec: &item.vec,
            decay: item.decay,
        })
        .collect();
    let mut model = load_model(db);
    let prev_total = model.total_samples();

    db.with_conn(|conn| {
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO preference_feedback
                 (asset_id, action, source_view, dense_features, sparse_labels, vec_space, vec_blob, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for (raw, raw_blob) in &items {
                let dense = extract_dense_features(raw, now);
                let sparse = extract_sparse_labels(raw);
                let knn = compute_knn_signals(
                    raw.vec_space.as_deref(),
                    raw.vec_f32.as_deref(),
                    &pool_refs,
                    None,
                );
                let full = combine_features(&dense, knn);

                for lbl in &sparse {
                    *model.sparse_counts.entry(lbl.clone()).or_insert(0) += 1;
                }
                if is_delete {
                    model.sample_delete += 1;
                } else {
                    model.sample_keep += 1;
                }

                let lr = (0.18 / (1.0 + (model.total_samples() as f32) * 0.015)).clamp(0.03, 0.18);
                sgd_step(&mut model, &full, &sparse, is_delete, lr, 1.0);

                let dense_blob = pack_dense(&dense);
                let sparse_json = serde_json::to_string(&sparse).unwrap_or_else(|_| "[]".into());
                stmt.execute(params![
                    raw.dto.id,
                    action,
                    source_view,
                    dense_blob,
                    sparse_json,
                    raw.vec_space.as_deref(),
                    raw_blob.as_deref(),
                    now
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    })?;

    model.updated_at = now;
    if prev_total / RECALIBRATE_INTERVAL < model.total_samples() / RECALIBRATE_INTERVAL {
        recalibrate_model(db, &mut model, now)?;
    }
    save_model(db, &model)
}

/// 轻量周期回放校准：用最近 1000 条反馈记录做 6 轮重放，保持全局权重稳定
fn recalibrate_model(
    db: &Database,
    model: &mut PreferenceModelState,
    now_ts: i64,
) -> Result<(), String> {
    struct ReplayRow {
        is_delete: bool,
        dense: [f32; DENSE_DIM],
        sparse: Vec<String>,
        vec_space: Option<String>,
        vec: Option<Vec<f32>>,
        decay: f32,
    }

    let rows: Vec<ReplayRow> = db.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT action, dense_features, sparse_labels, vec_space, vec_blob, created_at
             FROM preference_feedback
             WHERE action IN ('keep', 'delete')
             ORDER BY created_at DESC, id DESC
             LIMIT 1000",
        )?;
        let iter = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<Vec<u8>>>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in iter {
            let (action, dense_blob, sparse_json, vec_space, vec_blob, created_at) = row?;
            let dense = unpack_dense(&dense_blob);
            let sparse: Vec<String> = sparse_json
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let vec = match (vec_space.as_deref(), vec_blob.as_deref()) {
                (Some(sp), Some(bl)) => unpack_vec(sp, bl),
                _ => None,
            };
            let age_days = ((now_ts - created_at).max(0) as f32) / 86400.0;
            let decay = (-age_days / TIME_DECAY_DAYS).exp().clamp(0.15, 1.0);
            out.push(ReplayRow {
                is_delete: action == "delete",
                dense,
                sparse,
                vec_space,
                vec,
                decay,
            });
        }
        Ok(out)
    })?;

    if rows.len() < 4 {
        return Ok(());
    }

    // 留一法预计算每条记录的 kNN 信号（通过索引映射跳过自身，避免向量拷贝）
    let mut row_to_pool: Vec<Option<usize>> = Vec::with_capacity(rows.len());
    let mut pool_refs: Vec<PoolItemRef<'_>> = Vec::new();
    for row in &rows {
        if let (Some(sp), Some(vec)) = (row.vec_space.as_deref(), row.vec.as_deref()) {
            let p_idx = pool_refs.len();
            pool_refs.push(PoolItemRef {
                is_delete: row.is_delete,
                vec_space: sp,
                vec,
                decay: row.decay,
            });
            row_to_pool.push(Some(p_idx));
        } else {
            row_to_pool.push(None);
        }
    }

    let mut precomputed: Vec<([f32; TOTAL_DIM], Vec<String>, bool, f32)> =
        Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let knn = compute_knn_signals(
            row.vec_space.as_deref(),
            row.vec.as_deref(),
            &pool_refs,
            row_to_pool[idx],
        );
        precomputed.push((
            combine_features(&row.dense, knn),
            row.sparse.clone(),
            row.is_delete,
            row.decay,
        ));
    }

    let mut fresh = PreferenceModelState {
        version: model.version,
        sample_keep: model.sample_keep,
        sample_delete: model.sample_delete,
        bias: PRIOR_BIAS,
        weights: prior_weights().to_vec(),
        sparse_weights: HashMap::new(),
        sparse_counts: model.sparse_counts.clone(),
        updated_at: now_ts,
    };

    for epoch in 0..6 {
        let lr = 0.12 / (1.0 + epoch as f32 * 0.35);
        for (full, sparse, is_delete, decay) in precomputed.iter().rev() {
            sgd_step(&mut fresh, full, sparse, *is_delete, lr, *decay);
        }
    }

    *model = fresh;
    Ok(())
}

/// 生成「AI 猜你想删」7:2:1 混排牌组（排除已删、永久锁定与冷却中的照片）
pub fn build_smart_swipe_deck(
    db: &Database,
    limit: usize,
    content_tags: Option<&[String]>,
) -> Result<Vec<MediaAssetDto>, String> {
    let limit = limit.clamp(1, 60);
    let now = Utc::now().timestamp();
    let pool = load_feedback_pool(db, now)?;
    let pool_refs: Vec<PoolItemRef<'_>> = pool
        .iter()
        .map(|item| PoolItemRef {
            is_delete: item.is_delete,
            vec_space: &item.vec_space,
            vec: &item.vec,
            decay: item.decay,
        })
        .collect();
    let model = load_model(db);

    let candidates: Vec<CandidateRaw> = db.with_conn(|conn| {
        let mut conditions = vec![
            "a.deleted_at IS NULL".to_string(),
            "COALESCE(a.is_locked, 0) = 0".to_string(),
            "((a.cooldown_until IS NULL AND COALESCE(a.reviewed, 0) = 0) OR (a.cooldown_until IS NOT NULL AND a.cooldown_until <= ?1))".to_string(),
        ];
        let mut bind: Vec<Value> = vec![Value::Integer(now)];

        if let Some(tags) = content_tags.filter(|t| !t.is_empty()) {
            let p = bind.len() + 1;
            bind.push(Value::Text(serde_json::to_string(tags).unwrap_or_else(|_| "[]".into())));
            conditions.push(format!(
                "a.id IN (SELECT asset_id FROM asset_tags WHERE tag IN (SELECT value FROM json_each(?{p})))"
            ));
        }

        let sql = format!(
            "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                    a.media_type, a.is_cloud_only, a.file_size, a.duration,
                    COALESCE(a.taken_at, a.mtime), a.width, a.height,
                    a.media_subtypes, a.scan_stage, a.reviewed,
                    an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                    an.utility_category, an.utility_reason, an.ocr_summary,
                    an.overall_score,
                    COALESCE(a.keep_count, 0), a.cooldown_until, COALESCE(a.is_locked, 0),
                    an.exposure_score, COALESCE(an.has_face, 0), an.face_quality,
                    COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
                    COALESCE(an.has_barcode, 0), an.top_labels,
                    (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS content_tags,
                    (SELECT g.group_id FROM asset_groups g WHERE g.asset_id = a.id LIMIT 1) AS group_id,
                    sv.embedding,
                    an.feature_vec
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             LEFT JOIN semantic_vectors sv ON sv.asset_id = a.id
             WHERE {}
             ORDER BY RANDOM()
             LIMIT 1500",
            conditions.join(" AND ")
        );

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(bind.iter()), map_candidate_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().map(|(raw, _)| raw).collect())
    })?;

    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    struct ScoredItem {
        raw: CandidateRaw,
        prob: f32,
        full: [f32; TOTAL_DIM],
        knn: KnnSignals,
    }

    let mut scored: Vec<ScoredItem> = candidates
        .into_iter()
        .map(|raw| {
            let dense = extract_dense_features(&raw, now);
            let sparse = extract_sparse_labels(&raw);
            let knn = compute_knn_signals(
                raw.vec_space.as_deref(),
                raw.vec_f32.as_deref(),
                &pool_refs,
                None,
            );
            let full = combine_features(&dense, knn);
            let prob = sigmoid(predict_logit(&model, &full, &sparse));
            ScoredItem { raw, prob, full, knn }
        })
        .collect();

    // 7 : 2 : 1 混排配额
    let high_quota = ((limit as f32) * 0.70).round() as usize;
    let boundary_quota = ((limit as f32) * 0.20).round() as usize;
    let explore_quota = limit.saturating_sub(high_quota + boundary_quota);

    let mut picked_ids = HashSet::new();
    let mut used_groups = HashSet::new();
    let mut used_time_buckets = HashSet::new();
    let mut deck: Vec<MediaAssetDto> = Vec::with_capacity(limit);

    let try_pick = |item: &ScoredItem,
                    mode: &str,
                    enforce_diversity: bool,
                    picked_ids: &mut HashSet<i64>,
                    used_groups: &mut HashSet<i64>,
                    used_time_buckets: &mut HashSet<i64>,
                    deck: &mut Vec<MediaAssetDto>|
     -> bool {
        if picked_ids.contains(&item.raw.dto.id) {
            return false;
        }
        let time_bucket = item.raw.dto.taken_at / 120;
        if enforce_diversity {
            if let Some(gid) = item.raw.group_id {
                if used_groups.contains(&gid) {
                    return false;
                }
            } else if item.raw.dto.taken_at > 0 && used_time_buckets.contains(&time_bucket) {
                return false;
            }
        }
        picked_ids.insert(item.raw.dto.id);
        if let Some(gid) = item.raw.group_id {
            used_groups.insert(gid);
        }
        if item.raw.dto.taken_at > 0 {
            used_time_buckets.insert(time_bucket);
        }
        let mut dto = item.raw.dto.clone();
        dto.recommend_score = Some((item.prob * 100.0).round() / 100.0);
        dto.recommend_mode = Some(mode.to_string());
        dto.recommend_reasons = Some(build_reasons(&model, &item.full, item.knn, mode));
        deck.push(dto);
        true
    };

    // 1. 70% 高删除概率
    scored.sort_by(|a, b| b.prob.total_cmp(&a.prob));
    let mut added = 0;
    for item in &scored {
        if added >= high_quota {
            break;
        }
        if try_pick(
            item,
            "high_risk",
            true,
            &mut picked_ids,
            &mut used_groups,
            &mut used_time_buckets,
            &mut deck,
        ) {
            added += 1;
        }
    }

    // 2. 20% 边界不确定样本（主动学习，最接近 0.5）
    let mut boundary_indices: Vec<usize> = (0..scored.len()).collect();
    boundary_indices.sort_by(|&a, &b| {
        (scored[a].prob - 0.5)
            .abs()
            .total_cmp(&(scored[b].prob - 0.5).abs())
    });
    let mut boundary_added = 0;
    for idx in boundary_indices {
        if boundary_added >= boundary_quota {
            break;
        }
        let item = &scored[idx];
        if (0.35..=0.65).contains(&item.prob)
            && try_pick(
                item,
                "boundary",
                true,
                &mut picked_ids,
                &mut used_groups,
                &mut used_time_buckets,
                &mut deck,
            )
        {
            boundary_added += 1;
        }
    }

    // 3. 10% 纯随机探索（按 ID 与当前时间戳哈希扰动抽取，避免总是命中最低分）
    let mut explore_indices: Vec<usize> = (0..scored.len()).collect();
    let seed = now as u64;
    explore_indices.sort_by_key(|&idx| {
        let id = scored[idx].raw.dto.id as u64;
        (id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed).rotate_left(17)
    });
    let mut explore_added = 0;
    for idx in explore_indices {
        if explore_added >= explore_quota || deck.len() >= limit {
            break;
        }
        let item = &scored[idx];
        if try_pick(
            item,
            "explore",
            true,
            &mut picked_ids,
            &mut used_groups,
            &mut used_time_buckets,
            &mut deck,
        ) {
            explore_added += 1;
        }
    }

    // 4. 若因多样性去重导致不足 limit，放宽去重补足
    if deck.len() < limit {
        for item in &scored {
            if deck.len() >= limit {
                break;
            }
            try_pick(
                item,
                "high_risk",
                false,
                &mut picked_ids,
                &mut used_groups,
                &mut used_time_buckets,
                &mut deck,
            );
        }
    }

    Ok(deck)
}

pub fn get_stats(db: &Database) -> Result<PreferenceModelStatsDto, String> {
    let now = Utc::now().timestamp();
    let model = load_model(db);
    let (locked_count, cooling_count): (i64, i64) = db.with_conn(|conn| {
        conn.query_row(
            "SELECT
                SUM(CASE WHEN COALESCE(is_locked, 0) = 1 THEN 1 ELSE 0 END),
                SUM(CASE WHEN COALESCE(is_locked, 0) = 0 AND cooldown_until IS NOT NULL AND cooldown_until > ?1 THEN 1 ELSE 0 END)
             FROM assets
             WHERE deleted_at IS NULL",
            [now],
            |r| Ok((r.get::<_, Option<i64>>(0)?.unwrap_or(0), r.get::<_, Option<i64>>(1)?.unwrap_or(0))),
        )
    })?;

    let mut ranked: Vec<(usize, f32)> = model
        .weights
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(i, 5 | 6 | 7 | 18 | 20))
        .map(|(i, &w)| (i, w))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let top_delete_signals = ranked
        .iter()
        .filter(|(_, w)| *w > 0.35)
        .take(3)
        .map(|(i, _)| FEATURE_LABELS[*i].to_string())
        .collect();
    let top_keep_signals = ranked
        .iter()
        .rev()
        .filter(|(_, w)| *w < -0.35)
        .take(3)
        .map(|(i, _)| FEATURE_LABELS[*i].to_string())
        .collect();

    Ok(PreferenceModelStatsDto {
        stage: model.stage_label().to_string(),
        sample_keep: model.sample_keep,
        sample_delete: model.sample_delete,
        total_samples: model.total_samples(),
        locked_count,
        cooling_count,
        top_delete_signals,
        top_keep_signals,
        updated_at: model.updated_at,
    })
}

pub fn reset_model(db: &Database) -> Result<(), String> {
    db.with_conn(|conn| {
        conn.execute("DELETE FROM preference_feedback", [])?;
        conn.execute("DELETE FROM app_settings WHERE key = ?1", [MODEL_SETTINGS_KEY])?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_unit_vec(seed: usize) -> Vec<u8> {
        let mut v = vec![0.0f32; 768];
        for i in 0..16 {
            v[(seed * 17 + i) % 768] = 1.0;
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.into_iter()
            .flat_map(|x| f16::from_f32(x / norm).to_le_bytes())
            .collect()
    }

    #[test]
    fn cooldown_and_lock_exclude_assets_from_smart_deck() {
        let db = Database::open(Path::new(":memory:")).expect("open db");
        let now = Utc::now().timestamp();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                 VALUES (1, 'local', '/a/1.jpg', '1.jpg', 1000, ?1, ?1),
                        (2, 'local', '/a/2.jpg', '2.jpg', 1000, ?1, ?1),
                        (3, 'local', '/a/3.jpg', '3.jpg', 1000, ?1, ?1)",
                [now],
            )?;
            Ok(())
        })
        .unwrap();

        assert_eq!(cooldown_days_for_keep_count(1), 30);
        assert_eq!(cooldown_days_for_keep_count(2), 90);
        assert_eq!(cooldown_days_for_keep_count(3), 365);

        // 保留 1 号进入 30 天冷却，锁定 2 号永久保护
        db.mark_assets_reviewed(&[1], true).unwrap();
        db.set_asset_locked(2, true).unwrap();

        let deck = build_smart_swipe_deck(&db, 10, None).unwrap();
        assert_eq!(deck.len(), 1);
        assert_eq!(deck[0].id, 3);
    }

    #[test]
    fn blurry_cat_credit_assignment_disentangles_content_and_quality() {
        let db = Database::open(Path::new(":memory:")).expect("open db");
        let now = Utc::now().timestamp();
        let cat_vec = make_unit_vec(1);
        let trash_vec = make_unit_vec(2);

        db.with_conn(|conn| {
            // 1..=20: 清晰猫（将被保留）
            for id in 1..=20i64 {
                conn.execute(
                    "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                     VALUES (?1, 'local', ?2, 'cat.jpg', 3000000, ?3, ?3)",
                    params![id, format!("/cat/{id}.jpg"), now - id * 300],
                )?;
                conn.execute(
                    "INSERT INTO asset_analysis (asset_id, aesthetic_score, blur_score, exposure_score, overall_score, is_utility)
                     VALUES (?1, 0.72, 88.0, 85.0, 86.0, 0)",
                    [id],
                )?;
                conn.execute(
                    "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
                     VALUES (?1, 'm', ?2, 'p', '[\"cat\"]')",
                    params![id, &cat_vec],
                )?;
            }
            // 21..=35: 模糊废片（将被删除）
            for id in 21..=35i64 {
                conn.execute(
                    "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                     VALUES (?1, 'local', ?2, 'blur.jpg', 1000000, ?3, ?3)",
                    params![id, format!("/blur/{id}.jpg"), now - id * 300],
                )?;
                conn.execute(
                    "INSERT INTO asset_analysis (asset_id, aesthetic_score, blur_score, exposure_score, overall_score, is_utility, utility_category)
                     VALUES (?1, -0.65, 10.0, 35.0, 18.0, 1, 'blurry')",
                    [id],
                )?;
                conn.execute(
                    "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
                     VALUES (?1, 'm', ?2, 'p', '[]')",
                    params![id, &trash_vec],
                )?;
            }
            // 36: 一张模糊的猫（将被删除）
            conn.execute(
                "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                 VALUES (36, 'local', '/cat/blur_cat.jpg', 'blur_cat.jpg', 1500000, ?1, ?1)",
                [now],
            )?;
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, aesthetic_score, blur_score, exposure_score, overall_score, is_utility, utility_category)
                 VALUES (36, -0.60, 9.0, 40.0, 20.0, 1, 'blurry')",
                [],
            )?;
            conn.execute(
                "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
                 VALUES (36, 'm', ?1, 'p', '[\"cat\"]')",
                [&cat_vec],
            )?;

            // 测试候选：101 = 新清晰猫；102 = 新模糊猫
            conn.execute(
                "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                 VALUES (101, 'local', '/test/sharp_cat.jpg', 'sharp_cat.jpg', 3200000, ?1, ?1),
                        (102, 'local', '/test/blurry_cat.jpg', 'blurry_cat.jpg', 1200000, ?2, ?2)",
                params![now - 600, now - 1200],
            )?;
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, aesthetic_score, blur_score, exposure_score, overall_score, is_utility)
                 VALUES (101, 0.75, 90.0, 88.0, 88.0, 0),
                        (102, -0.62, 11.0, 38.0, 19.0, 1)",
                [],
            )?;
            conn.execute(
                "INSERT INTO semantic_vectors (asset_id, model, embedding, prompts, tags)
                 VALUES (101, 'm', ?1, 'p', '[\"cat\"]'),
                        (102, 'm', ?1, 'p', '[\"cat\"]')",
                [&cat_vec],
            )?;
            Ok(())
        })
        .unwrap();

        let keep_ids: Vec<i64> = (1..=20).collect();
        let del_ids: Vec<i64> = (21..=36).collect();
        record_feedback(&db, &keep_ids, "keep", "swipe").unwrap();
        record_feedback(&db, &del_ids, "delete", "swipe").unwrap();
        db.mark_assets_reviewed(&keep_ids, true).unwrap();
        db.with_conn(|c| {
            c.execute("UPDATE assets SET deleted_at = ?1 WHERE id BETWEEN 21 AND 36", [now])?;
            Ok(())
        })
        .unwrap();

        let deck = build_smart_swipe_deck(&db, 10, None).unwrap();
        let sharp_cat = deck.iter().find(|a| a.id == 101).expect("sharp cat present");
        let blurry_cat = deck.iter().find(|a| a.id == 102).expect("blurry cat present");
        let p_sharp = sharp_cat.recommend_score.unwrap();
        let p_blurry = blurry_cat.recommend_score.unwrap();

        assert!(p_sharp < 0.25, "sharp cat should stay low delete prob, got {p_sharp}");
        assert!(p_blurry > 0.65, "blurry cat should still surface as high delete prob, got {p_blurry}");
    }

    #[test]
    fn legacy_reviewed_without_cooldown_is_excluded_from_smart_deck() {
        let db = Database::open(Path::new(":memory:")).expect("open db");
        let now = Utc::now().timestamp();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at, reviewed, cooldown_until)
                 VALUES (1, 'local', '/a/1.jpg', '1.jpg', 1000, ?1, ?1, 1, NULL),
                        (2, 'local', '/a/2.jpg', '2.jpg', 1000, ?1, ?1, 0, NULL),
                        (3, 'local', '/a/3.jpg', '3.jpg', 1000, ?1, ?1, 1, ?2)",
                params![now, now - 60],
            )?;
            Ok(())
        })
        .unwrap();

        let deck = build_smart_swipe_deck(&db, 10, None).unwrap();
        let mut ids: Vec<i64> = deck.iter().map(|a| a.id).collect();
        ids.sort();
        assert_eq!(ids, vec![2, 3]);
    }

    #[test]
    fn batch_feedback_crossing_interval_triggers_recalibration() {
        let db = Database::open(Path::new(":memory:")).expect("open db");
        let now = Utc::now().timestamp();
        db.with_conn(|conn| {
            for id in 1..=25i64 {
                conn.execute(
                    "INSERT INTO assets (id, source_type, external_id, filename, file_size, mtime, taken_at)
                     VALUES (?1, 'local', ?2, 'p.jpg', 2000000, ?3, ?3)",
                    params![id, format!("/batch/{id}.jpg"), now - id * 180],
                )?;
                let is_del = id > 15;
                conn.execute(
                    "INSERT INTO asset_analysis (asset_id, aesthetic_score, blur_score, exposure_score, overall_score, is_utility)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        id,
                        if is_del { -0.5 } else { 0.6 },
                        if is_del { 15.0 } else { 85.0 },
                        if is_del { 40.0 } else { 80.0 },
                        if is_del { 22.0 } else { 82.0 },
                        i32::from(is_del)
                    ],
                )?;
            }
            Ok(())
        })
        .unwrap();

        let keep_ids: Vec<i64> = (1..=15).collect();
        let del_ids: Vec<i64> = (16..=25).collect();
        // 先提交 15 条，再一次性提交 10 条（15 -> 25 跨越 20），确认正常触发校准且模型权重已更新
        record_feedback(&db, &keep_ids, "keep", "swipe").unwrap();
        let before = load_model(&db);
        assert_eq!(before.total_samples(), 15);
        assert!(before.sparse_weights.is_empty());

        record_feedback(&db, &del_ids, "delete", "swipe").unwrap();
        let after = load_model(&db);
        assert_eq!(after.total_samples(), 25);
        assert_eq!(after.sample_keep, 15);
        assert_eq!(after.sample_delete, 10);
        // 校准后偏置与权重应当与初始先验发生合理变化
        assert_ne!(after.weights, prior_weights().to_vec());
        // 校准前后时间不同，updated_at 至少不倒退
        assert!(after.updated_at >= before.updated_at);
    }
}
