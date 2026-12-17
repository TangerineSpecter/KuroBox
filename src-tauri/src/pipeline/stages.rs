use crate::db::repository::AssetScanRow;
use crate::engine::cluster::{cluster_by_phash, HashCandidate, SimilarityLevel};
use crate::engine::dedup::{
    compute_dhash_64, compute_full_blake3, compute_partial_hash, compute_quality_metrics,
};
use crate::engine::scoring::{score_group_candidates, ScoringCandidate};
use crate::engine::utility::{classify_utility, UtilitySignals};
use crate::ffi::swift_bridge;
use crate::pipeline::EVENT_SCAN_PROGRESS;
use crate::protocol::thumb::generate_and_cache_thumbnail;
use crate::scanner::MediaSource;
use crate::state::AppState;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter};

/// 严格控制并发窗口（架构方案 6.3 节：防止内存峰值与 NPU 发热降频）
const THUMB_BATCH_SIZE: usize = 32;

pub fn run_all_stages(
    app: &AppHandle,
    state: &AppState,
    source: &dyn MediaSource,
    enable_vision_ai: bool,
    similarity_level: &str,
) -> Result<(), String> {
    let source_type = source.source_type();
    let source_id = source.source_id();
    let display_name = source.display_name();

    state.db.upsert_scan_source(source_type, &source_id, &display_name)?;

    // ==================== Stage 0：极速资产建库 ====================
    emit_stage(app, state, 0, "Stage 0 · 极速资产建库", 0, 0);
    let descriptors = source.enumerate()?;
    let total_found = descriptors.len();
    let (_updated, _skipped) = state.db.upsert_assets_batch(&descriptors)?;
    state.db.update_scan_source_count(&source_id, total_found as i64)?;
    emit_stage(app, state, 0, "Stage 0 · 元数据建库完成", total_found, total_found);

    if cancelled(state) {
        return Ok(());
    }

    let assets = state.db.load_active_assets_for_pipeline()?;
    let total_assets = assets.len();

    // ==================== Stage 1：本地完全重复秒杀 ====================
    emit_stage(app, state, 1, "Stage 1 · 完全重复极速比对", 0, total_assets);
    let exact_groups = run_stage1_exact_dedup(state, &assets);
    let dup_extra_count: usize = exact_groups.iter().map(|g| g.len().saturating_sub(1)).sum();
    state.update_progress(|p| p.duplicates_found = dup_extra_count);
    emit_stage(app, state, 1, "Stage 1 · 完全重复比对完成", total_assets, total_assets);

    if cancelled(state) {
        return Ok(());
    }

    // ==================== Stage 2：硬件缩略图 + 64-bit dHash + 清晰度 ====================
    let pending_images: Vec<&AssetScanRow> = assets
        .iter()
        .filter(|a| a.media_type == "image" && (a.phash.is_none() || a.scan_stage < 2))
        .collect();
    let pending_total = pending_images.len();
    emit_stage(app, state, 2, "Stage 2 · ImageIO 硬件缩略图与感知哈希", 0, pending_total);

    let processed_counter = AtomicUsize::new(0);
    for chunk in pending_images.chunks(THUMB_BATCH_SIZE) {
        if cancelled(state) {
            return Ok(());
        }

        let results: Vec<(i64, Option<(i64, i32, i32, f32, f32)>)> = chunk
            .par_iter()
            .map(|asset| {
                let cache_file = state.thumb_cache_path(asset.id);
                let Some(jpeg_bytes) = generate_and_cache_thumbnail(
                    &asset.source_type,
                    &asset.external_id,
                    &asset.media_type,
                    &cache_file,
                ) else {
                    return (asset.id, None);
                };

                let Ok(img) = image::load_from_memory(&jpeg_bytes) else {
                    return (asset.id, None);
                };
                let dhash = compute_dhash_64(&img);
                let (blur, exposure) = compute_quality_metrics(&img);
                let (w, h) = (img.width() as i32, img.height() as i32);
                (asset.id, Some((dhash, w, h, blur, exposure)))
            })
            .collect();

        for (asset_id, computed) in results {
            if let Some((dhash, w, h, blur, exposure)) = computed {
                let _ = state
                    .db
                    .update_asset_phash_and_dims(asset_id, dhash, w, h, blur, exposure);
            }
            let done = processed_counter.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 16 == 0 || done == pending_total {
                emit_stage(
                    app,
                    state,
                    2,
                    "Stage 2 · ImageIO 硬件缩略图与感知哈希",
                    done,
                    pending_total,
                );
            }
        }
    }

    if cancelled(state) {
        return Ok(());
    }

    // ==================== Stage 3：单次复合 Vision AI 推理（可选 / 按需走 NPU） ====================
    let refreshed_assets = state.db.load_active_assets_for_pipeline()?;
    let need_vision: Vec<&AssetScanRow> = refreshed_assets
        .iter()
        .filter(|a| a.media_type == "image" && a.scan_stage < 3)
        .collect();

    if enable_vision_ai && !need_vision.is_empty() {
        let vision_total = need_vision.len().min(600); // V1 首扫保护上限，避免大库首次卡顿
        emit_stage(app, state, 3, "Stage 3 · Apple Silicon Vision 视觉分析", 0, vision_total);

        for (idx, asset) in need_vision.iter().take(vision_total).enumerate() {
            if cancelled(state) {
                return Ok(());
            }
            let cache_file = state.thumb_cache_path(asset.id);
            if let Ok(bytes) = std::fs::read(&cache_file) {
                let is_screenshot = (asset.media_subtypes & 2) != 0;
                if let Ok(vision) = swift_bridge::analyze_image_vision(&bytes, is_screenshot) {
                    let labels_json = serde_json::to_string(&vision.labels).ok();
                    let util_class = classify_utility(&UtilitySignals {
                        media_type: &asset.media_type,
                        duration: 0.0,
                        width: asset.width,
                        height: asset.height,
                        taken_at: asset.taken_at,
                        media_subtypes: asset.media_subtypes,
                        is_vision_utility: vision.is_utility,
                        has_barcode: vision.has_barcode,
                        has_face: false,
                        blur_score: None,
                        exposure_score: None,
                        ocr_summary: vision.ocr_text.as_deref(),
                    });

                    let (is_util, util_cat, util_reason) = match util_class {
                        Some(u) => (u.is_utility, Some(u.category), Some(u.reason)),
                        None => (vision.is_utility, None, None),
                    };

                    let _ = state.db.upsert_asset_utility(
                        asset.id,
                        is_util,
                        util_cat.as_deref(),
                        util_reason.as_deref(),
                        Some(vision.aesthetic_score),
                        vision.has_barcode,
                        labels_json.as_deref(),
                        vision.ocr_text.as_deref(),
                    );
                }
            }
            if (idx + 1) % 8 == 0 || idx + 1 == vision_total {
                emit_stage(
                    app,
                    state,
                    3,
                    "Stage 3 · Apple Silicon Vision 视觉分析",
                    idx + 1,
                    vision_total,
                );
            }
        }
    }

    if cancelled(state) {
        return Ok(());
    }

    // ==================== Stage 4 & 5：分层相似聚类 + 组内优选打分 ====================
    emit_stage(app, state, 4, "Stage 4 · 分层聚类与最优照片打分", 0, refreshed_assets.len());

    let asset_map: HashMap<i64, &AssetScanRow> =
        refreshed_assets.iter().map(|a| (a.id, a)).collect();

    let mut exact_member_set: HashSet<i64> = HashSet::new();
    let mut final_groups: Vec<(i64, String, Vec<(i64, f32, bool, Vec<String>)>)> = Vec::new();
    let mut next_group_id: i64 = 1;

    for member_ids in exact_groups {
        if member_ids.len() < 2 {
            continue;
        }
        for &id in &member_ids {
            exact_member_set.insert(id);
        }
        let scored = score_members(&member_ids, &asset_map);
        final_groups.push((next_group_id, "exact".into(), scored));
        next_group_id += 1;
    }

    let level = SimilarityLevel::from_str_key(similarity_level);
    let hash_candidates: Vec<HashCandidate> = refreshed_assets
        .iter()
        .filter(|a| a.media_type == "image" && !exact_member_set.contains(&a.id))
        .filter_map(|a| {
            a.phash.map(|ph| HashCandidate {
                asset_id: a.id,
                phash: ph,
                taken_at: a.taken_at,
                file_size: a.file_size,
                width: a.width,
                height: a.height,
                is_cloud_only: a.is_cloud_only,
            })
        })
        .collect();

    let similar_clusters = cluster_by_phash(&hash_candidates, level);
    for (group_type, member_ids) in similar_clusters {
        let scored = score_members(&member_ids, &asset_map);
        final_groups.push((next_group_id, group_type, scored));
        next_group_id += 1;
    }

    let groups_count = final_groups.len();
    state.db.replace_asset_groups(&final_groups)?;
    state.update_progress(|p| p.similar_groups_found = groups_count);
    emit_stage(
        app,
        state,
        5,
        "Stage 5 · 优选打分与索引落盘完成",
        refreshed_assets.len(),
        refreshed_assets.len(),
    );

    Ok(())
}

/// Stage 1：按 file_size 分桶 -> 淘汰唯一大小文件（过滤 90%+）-> 头尾 16KB 哈希 -> 全量 BLAKE3。
fn run_stage1_exact_dedup(state: &AppState, assets: &[AssetScanRow]) -> Vec<Vec<i64>> {
    let mut size_buckets: HashMap<i64, Vec<&AssetScanRow>> = HashMap::new();
    for asset in assets {
        // iCloud 云端资产严禁下载算字节哈希（留待 Stage 4 基于 dHash + 分辨率 + file_size 判定）
        if asset.source_type == "local" && !asset.is_cloud_only && asset.file_size > 0 {
            size_buckets.entry(asset.file_size).or_default().push(asset);
        }
    }

    let same_size_candidates: Vec<&AssetScanRow> = size_buckets
        .into_values()
        .filter(|group| group.len() >= 2)
        .flatten()
        .collect();

    // 并发算头尾 16KB 局部哈希
    let partial_results: Vec<(i64, String, Option<[u8; 32]>)> = same_size_candidates
        .par_iter()
        .map(|a| {
            let h = compute_partial_hash(Path::new(&a.external_id)).ok();
            (a.id, a.external_id.clone(), h)
        })
        .collect();

    let mut partial_buckets: HashMap<[u8; 32], Vec<(i64, String)>> = HashMap::new();
    for (id, path, hash_opt) in partial_results {
        if let Some(h) = hash_opt {
            let _ = state.db.update_asset_hashes(id, Some(&h), None, 1);
            partial_buckets.entry(h).or_default().push((id, path));
        }
    }

    let collision_candidates: Vec<(i64, String)> = partial_buckets
        .into_values()
        .filter(|g| g.len() >= 2)
        .flatten()
        .collect();

    // 仅对局部哈希碰撞者算全量 BLAKE3
    let full_results: Vec<(i64, Option<[u8; 32]>)> = collision_candidates
        .par_iter()
        .map(|(id, path)| (*id, compute_full_blake3(Path::new(path)).ok()))
        .collect();

    let mut exact_buckets: HashMap<[u8; 32], Vec<i64>> = HashMap::new();
    for (id, hash_opt) in full_results {
        if let Some(h) = hash_opt {
            let _ = state.db.update_asset_hashes(id, None, Some(&h), 1);
            exact_buckets.entry(h).or_default().push(id);
        }
    }

    exact_buckets
        .into_values()
        .filter(|group| group.len() >= 2)
        .collect()
}

fn score_members(
    member_ids: &[i64],
    asset_map: &HashMap<i64, &AssetScanRow>,
) -> Vec<(i64, f32, bool, Vec<String>)> {
    let candidates: Vec<ScoringCandidate> = member_ids
        .iter()
        .filter_map(|id| asset_map.get(id))
        .map(|row| {
            let ext = Path::new(&row.filename)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            ScoringCandidate {
                asset_id: row.id,
                file_size: row.file_size,
                width: row.width,
                height: row.height,
                format_ext: ext,
                media_subtypes: row.media_subtypes,
                aesthetic_score: row.aesthetic_score,
                blur_score: row.blur_score,
                exposure_score: row.exposure_score,
                has_face: false,
                face_quality: None,
                has_closed_eye: false,
                has_smile: false,
            }
        })
        .collect();

    score_group_candidates(&candidates)
        .into_iter()
        .map(|s| (s.asset_id, s.score, s.is_recommended, s.reason_tags))
        .collect()
}

fn cancelled(state: &AppState) -> bool {
    state.scan_cancel.load(Ordering::SeqCst)
}

fn emit_stage(
    app: &AppHandle,
    state: &AppState,
    stage: u8,
    label: &str,
    processed: usize,
    total: usize,
) {
    let snapshot = state.update_progress(|p| {
        p.stage = stage;
        p.stage_label = label.to_string();
        p.processed = processed;
        p.total = total;
    });
    let _ = app.emit(EVENT_SCAN_PROGRESS, &snapshot);
}
