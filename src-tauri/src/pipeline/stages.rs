use crate::db::repository::{AssetScanRow, SUBTYPE_SCREENSHOT};
use crate::engine::cluster::{
    cluster_by_feature_vectors, cluster_by_phash, DisjointSet, HashCandidate, SimilarityLevel,
};
use crate::engine::dedup::{
    compute_dhash_and_quality, compute_full_blake3, compute_partial_hash, compute_quality_metrics,
    hamming_distance,
};
use crate::engine::scoring::{
    compute_asset_overall_score, score_group_candidates, ScoringCandidate, SingleAssetScoreInput,
};
use crate::engine::utility::{classify_utility, UtilitySignals};
use crate::ffi::swift_bridge;
use crate::pipeline::{EVENT_LIBRARY_UPDATED, EVENT_SCAN_PROGRESS};
use crate::protocol::thumb::{
    generate_and_cache_local_thumbnail, generate_and_cache_thumbnail,
};
use crate::scanner::MediaSource;
use crate::state::AppState;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter};

/// 严格控制并发窗口（架构方案 6.3 节：防止内存峰值与 NPU 发热降频）
const THUMB_BATCH_SIZE: usize = 32;
/// Stage 3B Apple Vision 轻量并发参数（兼顾 NPU 吞吐与发热控制）
const VISION_CONCURRENCY: usize = 3;
const VISION_BATCH_SIZE: usize = 6;

pub fn run_all_stages(
    app: Option<&AppHandle>,
    state: &AppState,
    source: &dyn MediaSource,
    enable_vision_ai: bool,
    similarity_level: &str,
) -> Result<(), String> {
    let source_type = source.source_type();
    let source_id = source.source_id();
    let display_name = source.display_name();

    state
        .db
        .upsert_scan_source(source_type, &source_id, &display_name)?;

    // ==================== Stage 0：极速资产建库 + 失效文件修剪 ====================
    emit_stage(app, state, 0, "Stage 0 · 极速资产建库", 0, 0);
    let known_snapshots = state.db.load_source_asset_snapshots(&source_id)?;
    let descriptors = source.enumerate(&known_snapshots)?;
    let total_found = descriptors.len();
    let (_updated, _skipped) = state.db.upsert_assets_batch(&descriptors)?;

    let seen_ids: HashSet<String> = descriptors
        .iter()
        .map(|d| d.external_id.clone())
        .collect();
    let _ = state
        .db
        .prune_missing_assets_for_source(&source_id, &seen_ids);
    state
        .db
        .update_scan_source_count(&source_id, total_found as i64)?;
    emit_stage(
        app,
        state,
        0,
        "Stage 0 · 元数据建库完成",
        total_found,
        total_found,
    );
    if let Some(app_handle) = app {
        let _ = app_handle.emit(EVENT_LIBRARY_UPDATED, total_found);
    }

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
    emit_stage(
        app,
        state,
        1,
        "Stage 1 · 完全重复比对完成",
        total_assets,
        total_assets,
    );

    if cancelled(state) {
        return Ok(());
    }

    // ==================== Stage 2：硬件缩略图 + 64-bit dHash + 清晰度 ====================
    let pending_thumbs: Vec<&AssetScanRow> = assets
        .iter()
        .filter(|a| a.phash.is_none() || a.scan_stage < 2)
        .collect();
    let pending_total = pending_thumbs.len();
    emit_stage(
        app,
        state,
        2,
        "Stage 2 · 硬件缩略图与感知哈希",
        0,
        pending_total,
    );

    let processed_counter = AtomicUsize::new(0);
    for chunk in pending_thumbs.chunks(THUMB_BATCH_SIZE) {
        if cancelled(state) {
            return Ok(());
        }

        type Analysis = (i64, i32, i32, f32, f32, &'static str);
        let results: Vec<(&AssetScanRow, Option<Analysis>)> = chunk
            .par_iter()
            .map(|&asset| {
                let cache_file = state.thumb_cache_path(asset.id);
                if asset.scan_stage < 2 && asset.phash.is_none() {
                    // 同路径替换文件后，旧缓存不能用于新照片的内容分类。
                    let _ = std::fs::remove_file(&cache_file);
                    let _ = std::fs::remove_file(state.thumb_hd_cache_path(asset.id));
                }
                let Some(jpeg_bytes) = generate_and_cache_thumbnail(
                    &asset.source_type,
                    &asset.external_id,
                    &asset.media_type,
                    &cache_file,
                ) else {
                    return (asset, None);
                };

                let Ok(img) = image::load_from_memory(&jpeg_bytes) else {
                    return (asset, None);
                };
                let (dhash, blur, exposure) = compute_dhash_and_quality(&img);
                let (w, h) = if asset.width > 0 && asset.height > 0 {
                    (asset.width, asset.height)
                } else {
                    (img.width() as i32, img.height() as i32)
                };
                let tone = crate::engine::ink::tone(&img.to_rgb8());
                (asset, Some((dhash, w, h, blur, exposure, tone)))
            })
            .collect();

        // 将整批 Stage 2 计算结果合并为单事务落盘，大幅减少 SQLite WAL 写锁竞争与磁盘 fsync 次数。
        let mut batch_updates: Vec<(i64, bool, &'static str, i64, i32, i32, f32, f32, f32)> =
            Vec::with_capacity(results.len());
        for (asset, computed) in results {
            if let Some((dhash, w, h, blur, exposure, tone)) = computed {
                let ext = Path::new(&asset.filename)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let overall = compute_asset_overall_score(&SingleAssetScoreInput {
                    width: w,
                    height: h,
                    format_ext: &ext,
                    media_subtypes: asset.media_subtypes,
                    aesthetic_score: asset.aesthetic_score,
                    blur_score: Some(blur),
                    exposure_score: Some(exposure),
                    has_face: asset.has_face,
                    face_quality: asset.face_quality,
                    has_closed_eye: asset.has_closed_eye,
                    has_smile: asset.has_smile,
                    is_utility: asset.is_utility,
                });
                batch_updates.push((
                    asset.id,
                    asset.media_type == "image",
                    tone,
                    dhash,
                    w,
                    h,
                    blur,
                    exposure,
                    overall,
                ));
            }
            let done = processed_counter.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 16 == 0 || done == pending_total {
                emit_stage(
                    app,
                    state,
                    2,
                    "Stage 2 · 硬件缩略图与感知哈希",
                    done,
                    pending_total,
                );
            }
        }
        if !batch_updates.is_empty() {
            state.db.with_conn(|conn| {
                let tx = conn.transaction()?;
                {
                    let mut ink_stmt = tx.prepare_cached(
                        "INSERT INTO ink_analysis(asset_id,tone,tone_version) VALUES (?1,?2,2)
                         ON CONFLICT(asset_id) DO UPDATE SET tone=excluded.tone, tone_version=2
                         WHERE ink_analysis.tone='unknown'",
                    )?;
                    let mut asset_stmt = tx.prepare_cached(
                        "UPDATE assets SET phash = ?2,
                                           width = CASE WHEN width = 0 THEN ?3 ELSE width END,
                                           height = CASE WHEN height = 0 THEN ?4 ELSE height END,
                                           scan_stage = MAX(scan_stage, 2)
                         WHERE id = ?1",
                    )?;
                    let mut analysis_stmt = tx.prepare_cached(
                        "INSERT INTO asset_analysis (asset_id, blur_score, exposure_score, overall_score)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(asset_id) DO UPDATE SET
                           blur_score = excluded.blur_score,
                           exposure_score = excluded.exposure_score,
                           overall_score = CASE
                             WHEN asset_analysis.aesthetic_score IS NULL THEN excluded.overall_score
                             ELSE asset_analysis.overall_score
                           END",
                    )?;
                    for &(id, is_img, tone, dhash, w, h, blur, exposure, overall) in &batch_updates {
                        if is_img {
                            ink_stmt.execute((id, tone))?;
                        }
                        asset_stmt.execute((id, dhash, w, h))?;
                        analysis_stmt.execute((id, blur, exposure, overall))?;
                    }
                }
                tx.commit()
            })?;
        }
    }

    if cancelled(state) {
        return Ok(());
    }

    crate::engine::ink::backfill_with_progress(state, app, 2, "Stage 2 · 画面色彩属性分析")?;

    // ==================== Stage 3：本地规则废片判定 + 可选 Vision AI NPU 复合分析 ====================
    let refreshed_assets = state.db.load_active_assets_for_pipeline()?;

    // 3A. 始终先执行确定性本地规则废片识别（极快，覆盖短视频、严重模糊、过曝、低清小图）
    let mut utility_rules: Vec<(i64, bool, String, String)> = Vec::new();
    for asset in &refreshed_assets {
        if cancelled(state) {
            return Ok(());
        }
        if asset.scan_stage >= 3 {
            continue;
        }
        if let Some(u) = classify_utility(&UtilitySignals {
            media_type: &asset.media_type,
            filename: &asset.filename,
            format_ext: &asset.format_ext,
            duration: asset.duration,
            width: asset.width,
            height: asset.height,
            taken_at: asset.taken_at,
            media_subtypes: asset.media_subtypes,
            is_vision_utility: false,
            has_barcode: false,
            has_face: asset.has_face,
            blur_score: asset.blur_score,
            exposure_score: asset.exposure_score,
            ocr_summary: None,
        }) {
            utility_rules.push((asset.id, u.is_utility, u.category, u.reason));
        }
    }
    if !utility_rules.is_empty() {
        let batch_refs: Vec<(i64, bool, &str, &str)> = utility_rules
            .iter()
            .map(|(id, is_util, cat, reason)| (*id, *is_util, cat.as_str(), reason.as_str()))
            .collect();
        let _ = state.db.upsert_asset_utility_rules_batch(&batch_refs);
    }

    // 3B. 开启 Vision AI 时执行 NPU 复合推理（FeaturePrint + 美学 + isUtility + 分类 + 二维码 + 按需 OCR）
    if enable_vision_ai {
        let enhanced = crate::engine::semantic::enabled(state);
        let missing = state.db.missing_classifications(enhanced)?;
        // 保留原有的每轮 600 项复合分析预算，其余图片只补标签和 OCR；优先本地可用图避免云端霸占队首。
        let need_vision = select_vision_candidates(
            &refreshed_assets,
            &missing,
            enhanced,
            600,
            |a| !a.is_cloud_only || state.thumb_cache_path(a.id).is_file(),
        );
        let vision_total = need_vision.len();
        if vision_total > 0 {
            let vision_label = if cfg!(target_os = "macos") {
                "Stage 3 · Apple Silicon Vision 视觉分析"
            } else {
                "Stage 3 · 本地视觉分析"
            };
            emit_stage(
                app,
                state,
                3,
                vision_label,
                0,
                vision_total,
            );

            let vision_pool = rayon::ThreadPoolBuilder::new()
                .num_threads(VISION_CONCURRENCY)
                .build()
                .ok();
            let mut processed = 0usize;

            for chunk in need_vision.chunks(VISION_BATCH_SIZE) {
                if cancelled(state) {
                    return Ok(());
                }

                let outcomes: Vec<Option<VisionWorkOutcome<'_>>> = match &vision_pool {
                    Some(pool) => pool.install(|| {
                        chunk
                            .par_iter()
                            .map(|&(asset, tags_only)| {
                                run_vision_item(state, asset, tags_only, enhanced)
                            })
                            .collect()
                    }),
                    None => chunk
                        .iter()
                        .map(|&(asset, tags_only)| {
                            run_vision_item(state, asset, tags_only, enhanced)
                        })
                        .collect(),
                };

                if cancelled(state) {
                    return Ok(());
                }

                for outcome in outcomes.into_iter().flatten() {
                    match outcome {
                        VisionWorkOutcome::TagsOnly { asset, vision } => {
                            state.db.save_classification(asset.id, &vision, !enhanced)?;
                        }
                        VisionWorkOutcome::Full {
                            asset,
                            vision,
                            is_screenshot_or_small,
                            labels_json,
                            is_util,
                            util_cat,
                            util_reason,
                            overall,
                        } => {
                            let vec_slice = if vision.feature_vec.is_empty() {
                                None
                            } else {
                                Some(vision.feature_vec.as_slice())
                            };
                            let _ = state.db.upsert_asset_utility(
                                asset.id,
                                is_util,
                                util_cat.as_deref(),
                                util_reason.as_deref(),
                                Some(vision.aesthetic_score),
                                vision.has_barcode,
                                labels_json.as_deref(),
                                if is_screenshot_or_small {
                                    Some(vision.ocr_text.as_deref().unwrap_or(""))
                                } else {
                                    None
                                },
                                vec_slice,
                                true,
                            );
                            let _ = state.db.update_asset_aesthetics_and_score(
                                asset.id,
                                vision.aesthetic_score,
                                vision.is_utility,
                                asset.blur_score,
                                asset.exposure_score,
                                overall,
                            );
                        }
                    }
                }

                processed = (processed + chunk.len()).min(vision_total);
                let vision_label = if cfg!(target_os = "macos") {
                    "Stage 3 · Apple Silicon Vision 视觉分析"
                } else {
                    "Stage 3 · 本地视觉分析"
                };
                emit_stage(
                    app,
                    state,
                    3,
                    vision_label,
                    processed,
                    vision_total,
                );
            }
        }
    }

    if cancelled(state) {
        return Ok(());
    }

    // ==================== Stage 4 & 5：分层相似聚类 + 候选人脸分析 + 优选打分 ====================
    emit_stage(
        app,
        state,
        4,
        "Stage 4 · 分层聚类与最优照片打分",
        0,
        refreshed_assets.len(),
    );

    let (groups_count, dup_count) =
        run_clustering_and_scoring_inner(app, state, similarity_level, Some(exact_groups))?;
    emit_stage(app, state, 4, "Stage 4 · 生成分组与刷新标签", 0, 0);
    state.db.refresh_content_tags(|| cancelled(state))?;
    state.update_progress(|p| {
        p.similar_groups_found = groups_count;
        p.duplicates_found = dup_count;
    });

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

/// 独立可复用的 Stage 4 & 5 聚类打分引擎：支持在切换相似度档位时秒级重算。
pub fn run_clustering_and_scoring(
    state: &AppState,
    similarity_level: &str,
) -> Result<(usize, usize), String> {
    run_clustering_and_scoring_with_progress(None, state, similarity_level)
}

pub fn run_clustering_and_scoring_with_progress(
    app: Option<&AppHandle>,
    state: &AppState,
    similarity_level: &str,
) -> Result<(usize, usize), String> {
    run_clustering_and_scoring_inner(app, state, similarity_level, None)
}

fn run_clustering_and_scoring_inner(
    app: Option<&AppHandle>,
    state: &AppState,
    similarity_level: &str,
    precomputed_exact: Option<Vec<Vec<i64>>>,
) -> Result<(usize, usize), String> {
    let mut assets = state.db.load_active_assets_for_pipeline()?;
    let generated = state.db.with_read_conn(|c| {
        let mut stmt = c.prepare("SELECT target FROM ink_outputs")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<HashSet<_>, _>>()
    })?;
    assets.retain(|a| !generated.contains(&a.external_id));
    let exact_groups = match precomputed_exact {
        Some(mut groups) => {
            let active_ids: HashSet<i64> = assets.iter().map(|a| a.id).collect();
            groups.retain_mut(|group| {
                group.retain(|id| active_ids.contains(id));
                group.len() >= 2
            });
            groups
        }
        None => run_stage1_exact_dedup(state, &assets),
    };
    let dup_extra_count: usize = exact_groups.iter().map(|g| g.len().saturating_sub(1)).sum();

    let mut grouped_member_ids: HashSet<i64> = HashSet::new();
    let mut raw_groups: Vec<(String, Vec<i64>)> = Vec::new();

    // 1. 本地完全重复组（BLAKE3 一致）
    for member_ids in exact_groups {
        if member_ids.len() < 2 {
            continue;
        }
        for &id in &member_ids {
            grouped_member_ids.insert(id);
        }
        raw_groups.push(("exact".into(), member_ids));
    }

    // 2. 同目录同名 RAW + JPG/HEIC 双格式配对组
    let mut raw_pair_buckets: HashMap<String, Vec<i64>> = HashMap::new();
    for asset in &assets {
        if grouped_member_ids.contains(&asset.id) {
            continue;
        }
        if let Some(cid) = asset.content_id.as_deref() {
            if cid.starts_with("raw:") {
                raw_pair_buckets
                    .entry(cid.to_string())
                    .or_default()
                    .push(asset.id);
            }
        }
    }
    for member_ids in raw_pair_buckets.into_values() {
        if member_ids.len() >= 2 {
            for &id in &member_ids {
                grouped_member_ids.insert(id);
            }
            raw_groups.push(("raw_pair".into(), member_ids));
        }
    }

    // 3. 图片 dHash 聚类（5分钟连拍时间窗 + 多索引哈希分桶 + 截图隔离 + 云端重复识别）
    let level = SimilarityLevel::from_str_key(similarity_level);
    let hash_candidates: Vec<HashCandidate> = assets
        .iter()
        .filter(|a| a.media_type == "image" && !grouped_member_ids.contains(&a.id))
        .filter_map(|a| {
            a.phash.map(|ph| HashCandidate {
                asset_id: a.id,
                phash: ph,
                taken_at: a.taken_at,
                file_size: a.file_size,
                width: a.width,
                height: a.height,
                is_cloud_only: a.is_cloud_only,
                is_screenshot: (a.media_subtypes & SUBTYPE_SCREENSHOT) != 0,
            })
        })
        .collect();

    for (group_type, member_ids) in cluster_by_phash(&hash_candidates, level) {
        for &id in &member_ids {
            grouped_member_ids.insert(id);
        }
        raw_groups.push((group_type, member_ids));
    }

    // 4. 若已有 Vision FeaturePrint 向量，补充跨角度语义相似聚类
    let feature_vecs = state.db.load_feature_vectors()?;
    let vec_candidates: Vec<(i64, Vec<f32>)> = feature_vecs
        .into_iter()
        .filter(|(id, _)| !grouped_member_ids.contains(id))
        .collect();

    if vec_candidates.len() >= 2 {
        for member_ids in cluster_by_feature_vectors(&vec_candidates, level) {
            for &id in &member_ids {
                grouped_member_ids.insert(id);
            }
            raw_groups.push(("similar".into(), member_ids));
        }
    }

    // 5. 同封面 + 近似时长重复视频组（按时长排序的 1.2s 滑动窗口，O(V log V)）
    let video_candidates: Vec<VideoHashCandidate> = assets
        .iter()
        .filter(|a| a.media_type == "video" && !grouped_member_ids.contains(&a.id))
        .filter_map(|a| {
            a.phash.map(|phash| VideoHashCandidate {
                asset_id: a.id,
                phash,
                duration: a.duration,
            })
        })
        .collect();
    for member_ids in cluster_duplicate_videos(&video_candidates) {
        raw_groups.push(("similar".into(), member_ids));
    }

    // Stage 5: 对已成组相似/连拍/重复候选图片精准运行 Apple Vision 美学与人脸质量检测
    let mut need_face_ids: Vec<i64> = Vec::new();
    let mut seen_faces: HashSet<i64> = HashSet::new();
    let mut need_aesthetics_rows: Vec<AssetScanRow> = Vec::new();
    let mut seen_aesthetics: HashSet<i64> = HashSet::new();
    let asset_lookup: HashMap<i64, &AssetScanRow> = assets.iter().map(|a| (a.id, a)).collect();

    for (gt, member_ids) in &raw_groups {
        for &id in member_ids {
            let Some(a) = asset_lookup.get(&id) else {
                continue;
            };
            if a.media_type != "image" {
                continue;
            }
            if (gt == "burst" || gt == "similar" || gt == "cloud_dup")
                && a.aesthetic_score.is_none()
                && seen_aesthetics.insert(id)
            {
                need_aesthetics_rows.push((*a).clone());
            }
            if (gt == "burst" || gt == "similar")
                && a.face_quality.is_none()
                && seen_faces.insert(id)
            {
                need_face_ids.push(id);
            }
        }
    }

    let mut refreshed_needed = false;
    let stage5_pool = if !need_aesthetics_rows.is_empty() || !need_face_ids.is_empty() {
        rayon::ThreadPoolBuilder::new()
            .num_threads(VISION_CONCURRENCY)
            .build()
            .ok()
    } else {
        None
    };

    if !need_aesthetics_rows.is_empty() {
        let batch_rows: Vec<AssetScanRow> = need_aesthetics_rows.into_iter().take(600).collect();
        let total = batch_rows.len();
        let mut done = 0usize;
        if app.is_some() {
            emit_stage(app, state, 4, "Stage 4 · 候选组美学评分", 0, total);
        }
        for chunk in batch_rows.chunks(8) {
            if cancelled(state) {
                break;
            }
            let scored_chunk: Vec<_> = match &stage5_pool {
                Some(pool) => pool.install(|| {
                    chunk
                        .par_iter()
                        .filter_map(|row| {
                            if cancelled(state) {
                                return None;
                            }
                            score_single_row_with_vision(state, row)
                        })
                        .collect()
                }),
                None => chunk
                    .iter()
                    .filter_map(|row| {
                        if cancelled(state) {
                            return None;
                        }
                        score_single_row_with_vision(state, row)
                    })
                    .collect(),
            };
            if cancelled(state) {
                break;
            }
            for (row, aes, is_vis_util, blur, exposure, overall) in scored_chunk {
                if state
                    .db
                    .update_asset_aesthetics_and_score(
                        row.id, aes, is_vis_util, blur, exposure, overall,
                    )
                    .is_ok()
                {
                    refreshed_needed = true;
                }
            }
            done = (done + chunk.len()).min(total);
            if app.is_some() {
                emit_stage(app, state, 4, "Stage 4 · 候选组美学评分", done, total);
            }
        }
    }

    if !need_face_ids.is_empty() && !cancelled(state) {
        let batch_ids: Vec<i64> = need_face_ids.into_iter().take(240).collect();
        let total = batch_ids.len();
        let mut done = 0usize;
        if app.is_some() {
            emit_stage(app, state, 4, "Stage 4 · 候选组人脸质量分析", 0, total);
        }
        for chunk in batch_ids.chunks(8) {
            if cancelled(state) {
                break;
            }
            let analyzed_chunk: Vec<(i64, swift_bridge::FaceAnalysis)> = match &stage5_pool {
                Some(pool) => pool.install(|| {
                    chunk
                        .par_iter()
                        .filter_map(|&id| {
                            if cancelled(state) {
                                return None;
                            }
                            let cache_file = state.thumb_cache_path(id);
                            let bytes = std::fs::read(&cache_file).ok()?;
                            let face = crate::platform::analyze_faces(&bytes).ok()?;
                            Some((id, face))
                        })
                        .collect()
                }),
                None => chunk
                    .iter()
                    .filter_map(|&id| {
                        if cancelled(state) {
                            return None;
                        }
                        let cache_file = state.thumb_cache_path(id);
                        let bytes = std::fs::read(&cache_file).ok()?;
                        let face = crate::platform::analyze_faces(&bytes).ok()?;
                        Some((id, face))
                    })
                    .collect(),
            };
            if cancelled(state) {
                break;
            }
            for (id, face) in analyzed_chunk {
                if state
                    .db
                    .update_asset_face_analysis(
                        id,
                        face.has_face,
                        face.face_quality,
                        face.has_closed_eye,
                        face.has_smile,
                    )
                    .is_ok()
                {
                    refreshed_needed = true;
                }
            }
            done = (done + chunk.len()).min(total);
            if app.is_some() {
                emit_stage(app, state, 4, "Stage 4 · 候选组人脸质量分析", done, total);
            }
        }
    }

    if refreshed_needed {
        // 重新拉取包含最新 Apple Vision 美学分与人脸字段的资产行用于优选打分
        assets = state.db.load_active_assets_for_pipeline()?;
    }

    let asset_map: HashMap<i64, &AssetScanRow> = assets.iter().map(|a| (a.id, a)).collect();
    let mut final_groups: Vec<(i64, String, Vec<(i64, f32, bool, Vec<String>)>)> =
        Vec::with_capacity(raw_groups.len());

    for (idx, (group_type, member_ids)) in raw_groups.into_iter().enumerate() {
        let scored = score_members(&member_ids, &asset_map);
        final_groups.push(((idx + 1) as i64, group_type, scored));
    }

    let groups_count = final_groups.len();
    state.db.replace_asset_groups(&final_groups)?;
    Ok((groups_count, dup_extra_count))
}

enum VisionWorkOutcome<'a> {
    TagsOnly {
        asset: &'a AssetScanRow,
        vision: swift_bridge::VisionAnalysis,
    },
    Full {
        asset: &'a AssetScanRow,
        vision: swift_bridge::VisionAnalysis,
        is_screenshot_or_small: bool,
        labels_json: Option<String>,
        is_util: bool,
        util_cat: Option<String>,
        util_reason: Option<String>,
        overall: f32,
    },
}

fn run_vision_item<'a>(
    state: &AppState,
    asset: &'a AssetScanRow,
    tags_only: bool,
    enhanced: bool,
) -> Option<VisionWorkOutcome<'a>> {
    if cancelled(state) {
        return None;
    }
    let cache_file = state.thumb_cache_path(asset.id);
    let bytes = generate_and_cache_local_thumbnail(
        &asset.source_type,
        &asset.external_id,
        &asset.media_type,
        &cache_file,
    )?;
    let is_screenshot = (asset.media_subtypes & SUBTYPE_SCREENSHOT) != 0;
    let small = (1..600).contains(&asset.width.max(asset.height));
    let is_screenshot_or_small = is_screenshot || small;
    let vision = crate::platform::analyze_image_vision(
        &bytes,
        is_screenshot_or_small,
        tags_only,
        !enhanced,
    )
    .ok()?;

    if tags_only {
        return Some(VisionWorkOutcome::TagsOnly { asset, vision });
    }

    let labels_json = if enhanced {
        None
    } else {
        serde_json::to_string(&vision.labels).ok()
    };
    let util_class = classify_utility(&UtilitySignals {
        media_type: &asset.media_type,
        filename: &asset.filename,
        format_ext: &asset.format_ext,
        duration: asset.duration,
        width: asset.width,
        height: asset.height,
        taken_at: asset.taken_at,
        media_subtypes: asset.media_subtypes,
        is_vision_utility: vision.is_utility,
        has_barcode: vision.has_barcode,
        has_face: asset.has_face,
        blur_score: asset.blur_score,
        exposure_score: asset.exposure_score,
        ocr_summary: vision.ocr_text.as_deref(),
    });

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let (is_util, util_cat, mut util_reason) = match util_class {
        Some(u) => (u.is_utility, Some(u.category), Some(u.reason)),
        None => (vision.is_utility, None, None),
    };

    #[cfg(target_os = "macos")]
    if is_util && util_cat.as_deref() == Some("document") {
        let ctx = serde_json::json!({
            "filename": asset.filename,
            "ocrSummary": vision.ocr_text,
            "isUtility": vision.is_utility,
            "hasBarcode": vision.has_barcode,
        });
        if let Ok(ai_summary) = swift_bridge::foundation_review_utility(&ctx.to_string()) {
            util_reason = Some(ai_summary);
        }
    }

    let ext = Path::new(&asset.filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let overall = compute_asset_overall_score(&SingleAssetScoreInput {
        width: asset.width,
        height: asset.height,
        format_ext: &ext,
        media_subtypes: asset.media_subtypes,
        aesthetic_score: Some(vision.aesthetic_score),
        blur_score: asset.blur_score,
        exposure_score: asset.exposure_score,
        has_face: asset.has_face,
        face_quality: asset.face_quality,
        has_closed_eye: asset.has_closed_eye,
        has_smile: asset.has_smile,
        is_utility: is_util,
    });

    Some(VisionWorkOutcome::Full {
        asset,
        vision,
        is_screenshot_or_small,
        labels_json,
        is_util,
        util_cat,
        util_reason,
        overall,
    })
}

fn select_vision_candidates<'a>(
    assets: &'a [AssetScanRow],
    missing: &HashSet<i64>,
    enhanced: bool,
    full_budget: usize,
    is_locally_ready: impl Fn(&AssetScanRow) -> bool,
) -> Vec<(&'a AssetScanRow, bool)> {
    let mut images: Vec<&'a AssetScanRow> = assets
        .iter()
        .filter(|a| a.media_type == "image")
        .collect();
    images.sort_by_key(|a| (!is_locally_ready(a), a.id));

    let mut remaining_budget = full_budget;
    images
        .into_iter()
        .filter_map(|a| {
            if a.scan_stage < 3 && remaining_budget > 0 {
                remaining_budget -= 1;
                Some((a, false))
            } else {
                let needs_ocr = a.media_subtypes & SUBTYPE_SCREENSHOT != 0
                    || (1..600).contains(&a.width.max(a.height));
                (missing.contains(&a.id) && (!enhanced || needs_ocr)).then_some((a, true))
            }
        })
        .collect()
}

fn score_single_row_with_vision(
    state: &AppState,
    row: &AssetScanRow,
) -> Option<(AssetScanRow, f32, bool, Option<f32>, Option<f32>, f32)> {
    let cache_file = state.thumb_cache_path(row.id);
    let bytes = generate_and_cache_local_thumbnail(
        &row.source_type,
        &row.external_id,
        &row.media_type,
        &cache_file,
    )?;
    let (aes, is_vis_util) = crate::platform::score_image_aesthetics(&bytes).ok()?;
    let (blur, exposure) = image::load_from_memory(&bytes)
        .ok()
        .map(|img| compute_quality_metrics(&img))
        .map(|(b, e)| (Some(b), Some(e)))
        .unwrap_or((row.blur_score, row.exposure_score));

    let ext = Path::new(&row.filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let overall = compute_asset_overall_score(&SingleAssetScoreInput {
        width: row.width,
        height: row.height,
        format_ext: &ext,
        media_subtypes: row.media_subtypes,
        aesthetic_score: Some(aes),
        blur_score: blur,
        exposure_score: exposure,
        has_face: row.has_face,
        face_quality: row.face_quality,
        has_closed_eye: row.has_closed_eye,
        has_smile: row.has_smile,
        is_utility: row.is_utility || is_vis_util,
    });

    Some((row.clone(), aes, is_vis_util, blur, exposure, overall))
}

/// 批量用 Apple Vision 美学评分模型评估未评分图片，实时落盘并推送 0~100 分布刷新事件。
pub fn run_batch_vision_scoring(
    app: Option<&AppHandle>,
    state: &AppState,
    max_count: usize,
    similarity_level: &str,
) -> Result<(usize, usize), String> {
    let candidates = state.db.load_images_for_vision_scoring(max_count)?;
    let total = candidates.len();
    let aesthetic_label = if cfg!(target_os = "macos") {
        "Apple Vision 美学评分中"
    } else {
        "本地美学评分中"
    };
    emit_stage(app, state, 3, aesthetic_label, 0, total);

    let mut processed = 0usize;
    let mut updated_any = false;

    for chunk in candidates.chunks(THUMB_BATCH_SIZE) {
        if cancelled(state) {
            break;
        }
        let results: Vec<_> = chunk
            .par_iter()
            .filter_map(|row| score_single_row_with_vision(state, row))
            .collect();

        if !results.is_empty() {
            let db_ok = state
                .db
                .with_conn(|conn| {
                    let tx = conn.transaction()?;
                    {
                        let mut an_stmt = tx.prepare_cached(
                            "INSERT INTO asset_analysis (asset_id, aesthetic_score, is_utility, blur_score, exposure_score, overall_score)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                             ON CONFLICT(asset_id) DO UPDATE SET
                               aesthetic_score = excluded.aesthetic_score,
                               is_utility = CASE WHEN excluded.is_utility = 1 THEN 1 ELSE asset_analysis.is_utility END,
                               blur_score = COALESCE(excluded.blur_score, asset_analysis.blur_score),
                               exposure_score = COALESCE(excluded.exposure_score, asset_analysis.exposure_score),
                               overall_score = excluded.overall_score",
                        )?;
                        let mut stage_stmt = tx.prepare_cached(
                            "UPDATE assets SET scan_stage = MAX(scan_stage, 3) WHERE id = ?1",
                        )?;
                        for (row, aes, is_vis_util, blur, exposure, overall) in &results {
                            an_stmt.execute(rusqlite::params![
                                row.id,
                                aes,
                                i32::from(*is_vis_util),
                                blur,
                                exposure,
                                overall
                            ])?;
                            stage_stmt.execute(rusqlite::params![row.id])?;
                        }
                    }
                    tx.commit()
                })
                .is_ok();
            if db_ok {
                updated_any = true;
            }
        }

        processed += chunk.len();
        emit_stage(
            app,
            state,
            3,
            aesthetic_label,
            processed.min(total),
            total,
        );

        if updated_any && processed % 160 == 0 {
            if let Some(app_handle) = app {
                let _ = app_handle.emit(EVENT_LIBRARY_UPDATED, processed);
            }
        }
    }

    if updated_any && !cancelled(state) {
        return run_clustering_and_scoring_with_progress(app, state, similarity_level);
    }

    let groups_count = state.db.query_asset_groups(None, 500).map(|g| g.len()).unwrap_or(0);
    Ok((groups_count, 0))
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

    // 优先复用数据库已持久化的 partial_hash，仅对缺失哈希的文件读盘计算
    let mut partial_buckets: HashMap<[u8; 32], Vec<&AssetScanRow>> = HashMap::new();
    let mut need_partial: Vec<&AssetScanRow> = Vec::new();
    for &a in &same_size_candidates {
        if let Some(h) = a.partial_hash {
            partial_buckets.entry(h).or_default().push(a);
        } else {
            need_partial.push(a);
        }
    }

    if !need_partial.is_empty() {
        let partial_results: Vec<(&AssetScanRow, Option<[u8; 32]>)> = need_partial
            .par_iter()
            .map(|&a| (a, compute_partial_hash(Path::new(&a.external_id)).ok()))
            .collect();
        let mut partial_to_save: Vec<(i64, [u8; 32])> = Vec::new();
        for (asset, hash_opt) in partial_results {
            if let Some(h) = hash_opt {
                partial_to_save.push((asset.id, h));
                partial_buckets.entry(h).or_default().push(asset);
            }
        }
        if !partial_to_save.is_empty() {
            let _ = state.db.with_conn(|conn| {
                let tx = conn.transaction()?;
                {
                    let mut stmt = tx.prepare_cached(
                        "UPDATE assets SET partial_hash = ?2, scan_stage = MAX(scan_stage, 1) WHERE id = ?1",
                    )?;
                    for (id, h) in &partial_to_save {
                        stmt.execute(rusqlite::params![id, h.as_slice()])?;
                    }
                }
                tx.commit()
            });
        }
    }

    let collision_candidates: Vec<&AssetScanRow> = partial_buckets
        .into_values()
        .filter(|g| g.len() >= 2)
        .flatten()
        .collect();

    // 优先复用数据库已持久化的 blake3_hash，仅对缺失者读盘计算全量 BLAKE3
    let mut exact_buckets: HashMap<[u8; 32], Vec<i64>> = HashMap::new();
    let mut need_full: Vec<&AssetScanRow> = Vec::new();
    for &a in &collision_candidates {
        if let Some(h) = a.blake3_hash {
            exact_buckets.entry(h).or_default().push(a.id);
        } else {
            need_full.push(a);
        }
    }

    if !need_full.is_empty() {
        let full_results: Vec<(i64, Option<[u8; 32]>)> = need_full
            .par_iter()
            .map(|&a| (a.id, compute_full_blake3(Path::new(&a.external_id)).ok()))
            .collect();
        let mut full_to_save: Vec<(i64, [u8; 32])> = Vec::new();
        for (id, hash_opt) in full_results {
            if let Some(h) = hash_opt {
                full_to_save.push((id, h));
                exact_buckets.entry(h).or_default().push(id);
            }
        }
        if !full_to_save.is_empty() {
            let _ = state.db.with_conn(|conn| {
                let tx = conn.transaction()?;
                {
                    let mut stmt = tx.prepare_cached(
                        "UPDATE assets SET blake3_hash = ?2, scan_stage = MAX(scan_stage, 1) WHERE id = ?1",
                    )?;
                    for (id, h) in &full_to_save {
                        stmt.execute(rusqlite::params![id, h.as_slice()])?;
                    }
                }
                tx.commit()
            });
        }
    }

    exact_buckets
        .into_values()
        .filter(|group| group.len() >= 2)
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct VideoHashCandidate {
    asset_id: i64,
    phash: i64,
    duration: f64,
}

/// 按视频时长排序后使用 1.2s 滑动窗口比对封面 dHash（过滤 NaN/负时长防止破坏窗口单调性）。
fn cluster_duplicate_videos(candidates: &[VideoHashCandidate]) -> Vec<Vec<i64>> {
    let mut sorted: Vec<VideoHashCandidate> = candidates
        .iter()
        .copied()
        .filter(|c| c.duration.is_finite() && c.duration >= 0.0)
        .collect();
    if sorted.len() < 2 {
        return Vec::new();
    }

    sorted.sort_by(|a, b| a.duration.total_cmp(&b.duration));

    let mut dsu = DisjointSet::new(sorted.len());
    for i in 0..sorted.len() {
        for j in (i + 1)..sorted.len() {
            if sorted[j].duration - sorted[i].duration > 1.2 {
                break;
            }
            if hamming_distance(sorted[i].phash, sorted[j].phash) <= 2 {
                dsu.union(i, j);
            }
        }
    }

    let mut clusters: HashMap<usize, Vec<i64>> = HashMap::new();
    for (i, item) in sorted.iter().enumerate() {
        clusters.entry(dsu.find(i)).or_default().push(item.asset_id);
    }
    clusters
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
                has_face: row.has_face,
                face_quality: row.face_quality,
                has_closed_eye: row.has_closed_eye,
                has_smile: row.has_smile,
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
    app: Option<&AppHandle>,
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
    if let Some(app_handle) = app {
        let _ = app_handle.emit(EVENT_SCAN_PROGRESS, &snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repository::AssetQueryFilter;
    use crate::db::Database;
    use crate::scanner::local::LocalDirectorySource;

    #[test]
    fn replacing_same_size_file_invalidates_exact_group_and_cached_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(Database::open(Path::new(":memory:")).unwrap(), dir.path().join("thumbs"));
        let mut items = ["a.jpg", "b.jpg"].map(|name| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"same").unwrap();
            crate::scanner::MediaDescriptor {
                source_type: "local".into(),
                source_root: dir.path().to_string_lossy().into_owned(),
                external_id: path.to_string_lossy().into_owned(),
                filename: name.into(),
                format_ext: "jpg".into(),
                media_type: "image".into(),
                is_cloud_only: false,
                file_size: 4,
                duration: 0.0,
                mtime: 1,
                taken_at: 1,
                width: 1,
                height: 1,
                media_subtypes: 0,
                content_id: None,
            }
        });
        let load = || state.db.load_active_assets_for_pipeline().unwrap();
        state.db.upsert_assets_batch(&items).unwrap();
        assert_eq!(run_stage1_exact_dedup(&state, &load()).len(), 1);
        state.db.with_conn(|conn| {
            conn.execute_batch(
                "INSERT INTO asset_groups(group_id, asset_id, group_type) SELECT 1, id, 'exact' FROM assets;
                 UPDATE assets SET phash = 42, scan_stage = 3;",
            )
        }).unwrap();

        std::fs::write(&items[1].external_id, b"diff").unwrap();
        items[1].mtime += 1;
        state.db.upsert_assets_batch(&items).unwrap();
        let rows = load();
        assert!(rows[0].partial_hash.is_some() && rows[0].blake3_hash.is_some());
        assert!(rows[1].partial_hash.is_none() && rows[1].blake3_hash.is_none());
        assert!(rows[1].phash.is_none());
        assert!(state.db.query_asset_groups(None, 10).unwrap().is_empty());
        assert!(run_stage1_exact_dedup(&state, &rows).is_empty());
    }

    #[test]
    fn e2e_local_directory_pipeline_detects_exact_burst_raw_and_utility() {
        let root = std::env::temp_dir().join("kurobox_e2e_pipeline_test");
        let _ = std::fs::remove_dir_all(&root);
        let photos_dir = root.join("photos");
        let cache_dir = root.join("thumbs");
        std::fs::create_dir_all(&photos_dir).expect("create photos dir");

        // 1. 两张字节完全一致的 JPG -> exact 组
        let base_img = image::RgbImage::from_fn(800, 600, |x, y| {
            let v = ((x * 7 + y * 13) % 255) as u8;
            image::Rgb([v, v.wrapping_add(40), 180])
        });
        let jpg_a = photos_dir.join("IMG_1001.jpg");
        let jpg_b = photos_dir.join("IMG_1001_copy.jpg");
        base_img.save(&jpg_a).expect("save jpg_a");
        std::fs::copy(&jpg_a, &jpg_b).expect("copy jpg_b");

        // 2. 两张极近似连拍 PNG -> burst 组
        let burst_a = image::RgbaImage::from_fn(800, 600, |x, y| {
            let stripe = if ((x / 16) + (y / 16)) % 2 == 0 { 220 } else { 40 };
            image::Rgba([stripe, 110, 80, 255])
        });
        let mut burst_b = burst_a.clone();
        burst_b.put_pixel(10, 10, image::Rgba([255, 255, 255, 255]));
        burst_a
            .save(photos_dir.join("Burst_01.png"))
            .expect("save burst_01");
        burst_b
            .save(photos_dir.join("Burst_02.png"))
            .expect("save burst_02");

        // 3. 严重纯黑/极低清晰度实拍废片 -> utility (blurry)
        let dark_img = image::RgbImage::from_pixel(800, 600, image::Rgb([2, 2, 2]));
        dark_img
            .save(photos_dir.join("Pocket_Dark.jpg"))
            .expect("save dark_img");

        // 4. 低清小图 -> utility (meme)
        let tiny_img = image::RgbaImage::from_fn(280, 280, |x, y| {
            image::Rgba([(x % 200) as u8, (y % 200) as u8, 150, 255])
        });
        tiny_img
            .save(photos_dir.join("Meme_Tiny.png"))
            .expect("save tiny_img");

        // 5. 命名截图 -> SUBTYPE_SCREENSHOT
        let shot_img = image::RgbaImage::from_fn(1170, 2532, |x, y| {
            image::Rgba([((x + y) % 240) as u8, 220, 200, 255])
        });
        shot_img
            .save(photos_dir.join("Screenshot_20250101.png"))
            .expect("save screenshot");

        // 6. RAW + JPG 双份冗余 -> raw_pair 组（独立图像内容，避免与 exact 组字节碰撞）
        let raw_jpg = image::RgbImage::from_fn(800, 600, |x, y| {
            let v = ((x * 11 + y * 5) % 255) as u8;
            image::Rgb([200, v, v.wrapping_add(20)])
        });
        raw_jpg
            .save(photos_dir.join("IMG_2000.jpg"))
            .expect("save raw pair jpg");
        std::fs::write(photos_dir.join("IMG_2000.dng"), b"DUMMY_DNG_BYTES_FOR_TEST")
            .expect("save dummy dng");

        let db = Database::open(&root.join("test.db")).expect("open sqlite db");
        let state = AppState::new(db, cache_dir);
        let source = LocalDirectorySource::new(photos_dir.clone());

        run_all_stages(None, &state, &source, false, "standard")
            .expect("run_all_stages should succeed");

        let overview = state
            .db
            .get_library_overview(300)
            .expect("get_library_overview");
        assert!(overview.has_real_data);
        assert_eq!(overview.total_count, 9);
        assert_eq!(overview.screenshots_count, 1);
        assert!(overview.duplicates_count >= 1);
        assert!(overview.similar_groups_count >= 3);
        assert!(overview.utility_count >= 2);
        assert!(!overview.insights.monthly_by_year.is_empty());
        for item in &overview.insights.monthly_by_year {
            let month_sum: i64 = item.months.iter().map(|m| m.count).sum();
            assert_eq!(item.total, month_sum);
        }

        let groups = state.db.query_asset_groups(None, 50).expect("query groups");
        assert_eq!(overview.similar_groups_count, groups.len() as i64);
        let second = state.db.query_asset_groups_page(None, 1, 1).expect("second group");
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].group_id, groups[1].group_id);
        assert!(groups.iter().any(|g| g.group_type == "exact"));
        assert!(groups.iter().any(|g| g.group_type == "raw_pair"));
        assert!(groups
            .iter()
            .any(|g| g.group_type == "burst" || g.group_type == "similar"));

        let page = state
            .db
            .query_assets_page(&AssetQueryFilter {
                search: Some("Screenshot".into()),
                ..Default::default()
            })
            .expect("query_assets_page");
        assert_eq!(page.total_count, 1);
        assert_eq!(page.items[0].filename, "Screenshot_20250101.png");

        let id = page.items[0].id;
        state
            .db
            .mark_assets_reviewed(&[id], true)
            .expect("mark reviewed");
        let after_overview = state.db.get_library_overview(300).expect("overview after review");
        assert_eq!(after_overview.unreviewed_total, 8);
        assert_eq!(after_overview.insights.score_distribution.len(), 10);
        assert!(after_overview.insights.total_scored_count >= 7);

        let scored_page = state
            .db
            .query_assets_page(&AssetQueryFilter {
                score_min: Some(0.0),
                score_max: Some(100.0),
                sort_by: Some("score_desc".into()),
                ..Default::default()
            })
            .expect("query scored assets desc");
        assert!(scored_page.total_count >= 7);
        for pair in scored_page.items.windows(2) {
            let s0 = pair[0].overall_score.unwrap_or(0.0);
            let s1 = pair[1].overall_score.unwrap_or(0.0);
            assert!(s0 >= s1);
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn video_sliding_window_clusters_same_cover_and_duration_only() {
        let candidates = vec![
            VideoHashCandidate {
                asset_id: 1,
                phash: 0b1111_0000_1010_0101,
                duration: 12.0,
            },
            VideoHashCandidate {
                asset_id: 2,
                phash: 0b1111_0000_1010_0111, // hamming = 1
                duration: 12.9,                // diff = 0.9s <= 1.2s
            },
            VideoHashCandidate {
                asset_id: 3,
                phash: 0b1111_0000_1010_0101, // same cover but diff = 3.0s > 1.2s
                duration: 15.0,
            },
            VideoHashCandidate {
                asset_id: 4,
                phash: !0b1111_0000_1010_0101, // duration close but different cover
                duration: 12.4,
            },
        ];

        let mut groups = cluster_duplicate_videos(&candidates);
        assert_eq!(groups.len(), 1);
        groups[0].sort();
        assert_eq!(groups[0], vec![1, 2]);
    }

    #[test]
    fn vision_candidate_selection_prioritizes_locally_ready_assets() {
        let make_row = |id: i64, is_cloud_only: bool, scan_stage: i32| AssetScanRow {
            id,
            source_type: "photokit".into(),
            source_root: "macos-photos-library".into(),
            external_id: format!("id-{id}"),
            filename: format!("IMG_{id}.HEIC"),
            format_ext: "heic".into(),
            media_type: "image".into(),
            is_cloud_only,
            file_size: 1024,
            duration: 0.0,
            taken_at: 0,
            width: 1200,
            height: 900,
            media_subtypes: 0,
            content_id: None,
            partial_hash: None,
            blake3_hash: None,
            phash: Some(id),
            scan_stage,
            aesthetic_score: None,
            blur_score: None,
            exposure_score: None,
            has_face: false,
            face_quality: None,
            has_closed_eye: false,
            has_smile: false,
            is_utility: false,
            overall_score: None,
        };

        let assets = vec![
            make_row(1, true, 2),
            make_row(2, true, 2),
            make_row(3, false, 2),
            make_row(4, false, 2),
        ];
        let missing = HashSet::new();
        let selected = select_vision_candidates(&assets, &missing, true, 2, |a| !a.is_cloud_only);
        let ids: Vec<(i64, bool)> = selected.into_iter().map(|(a, t)| (a.id, t)).collect();
        assert_eq!(ids, vec![(3, false), (4, false)]);
    }

    #[test]
    fn upsert_asset_utility_rules_batch_skips_missing_asset_fk() {
        let db = Database::open(Path::new(":memory:")).expect("open memory db");
        db.with_conn(|c| {
            c.execute(
                "INSERT INTO assets(id,source_type,external_id,filename,mtime,file_size)
                 VALUES (1,'local','/tmp/a.jpg','a.jpg',1,100)",
                [],
            )?;
            Ok(())
        })
        .unwrap();

        let batch = vec![
            (999_999, true, "blurry", "不存在的资产"),
            (1, true, "blurry", "有效资产"),
        ];
        db.upsert_asset_utility_rules_batch(&batch)
            .expect("batch should skip missing fk without rolling back valid rows");

        let cat: String = db
            .with_conn(|c| {
                c.query_row(
                    "SELECT utility_category FROM asset_analysis WHERE asset_id = 1",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(cat, "blurry");
    }
}
