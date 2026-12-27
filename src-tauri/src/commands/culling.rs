use crate::db::repository::{SUBTYPE_RAW};
use crate::engine::culling::{
    analyze_optical_metrics, detect_photo_theme, evaluate_culling, write_xmp_sidecar,
    CullingInput, PhotoTheme,
};
use crate::platform;
use crate::state::AppState;
use chrono::Utc;
use rayon::prelude::*;
use rusqlite::{params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderNodeDto {
    pub source_id: i64,
    pub source_type: String,
    pub source_role: String,
    pub source_name: String,
    pub source_root: String,
    pub rel_dir: String,
    pub display_name: String,
    pub is_source_root: bool,
    pub total_count: i64,
    pub image_count: i64,
    pub raw_count: i64,
    pub total_bytes: i64,
    pub culled_count: i64,
    pub star5_count: i64,
    pub star4_count: i64,
    pub reject_count: i64,
    pub latest_taken_at: i64,
    pub cover_thumb_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingAssetDto {
    pub id: i64,
    pub source_type: String,
    pub source_root: String,
    pub rel_dir: String,
    pub external_id: String,
    pub filename: String,
    pub format_ext: String,
    pub file_size: i64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub is_raw: bool,
    pub is_cloud_only: bool,
    pub content_id: Option<String>,
    pub thumb_url: String,
    pub hd_thumb_url: String,
    pub photo_theme: String,
    pub ai_rating: Option<i32>,
    pub user_rating: Option<i32>,
    pub effective_rating: i32,
    pub pick_flag: i32, // -1 废片, 0 未标, 1 留用
    pub quality_score: Option<f32>,
    pub subject_sharpness: Option<f32>,
    pub global_sharpness: Option<f32>,
    pub highlight_clip_pct: Option<f32>,
    pub shadow_clip_pct: Option<f32>,
    pub reasons: Vec<String>,
    pub has_face: bool,
    pub has_closed_eye: bool,
    pub has_smile: bool,
    pub xmp_synced_at: Option<i64>,
    pub content_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CullingSummaryDto {
    pub total_count: i64,
    pub raw_count: i64,
    pub culled_count: i64,
    pub picks_count: i64,
    pub rejects_count: i64,
    pub reject_bytes: i64,
    pub star5_count: i64,
    pub star4_count: i64,
    pub star3_count: i64,
    pub star2_count: i64,
    pub star1_count: i64,
    pub unrated_count: i64,
    pub portrait_count: i64,
    pub landscape_count: i64,
    pub animal_count: i64,
    pub night_count: i64,
    pub other_theme_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingPageDto {
    pub items: Vec<CullingAssetDto>,
    pub total_count: i64,
    pub summary: CullingSummaryDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CullingQueryFilter {
    pub source_root: Option<String>,
    pub rel_dir: Option<String>,
    pub include_subfolders: Option<bool>,
    pub filter_mode: Option<String>, // all | picks | rejects | star5 | star4plus | star3plus | unrated
    pub theme: Option<String>,       // all | portrait | landscape | animal | night | food | general
    pub only_raw: Option<bool>,
    pub sort_by: Option<String>,     // date_desc | date_asc | rating_desc | sharpness_desc | filename_asc
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingRunRequest {
    pub source_root: Option<String>,
    pub rel_dir: Option<String>,
    pub include_subfolders: Option<bool>,
    pub theme_preset: Option<String>, // auto | portrait | landscape | animal | night | food | general
    pub only_unrated: Option<bool>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingRunResult {
    pub processed_count: usize,
    pub star5_count: usize,
    pub star4_count: usize,
    pub reject_count: usize,
    pub skipped_cloud_count: usize,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XmpExportRequest {
    pub source_root: Option<String>,
    pub rel_dir: Option<String>,
    pub include_subfolders: Option<bool>,
    pub asset_ids: Option<Vec<i64>>,
    pub min_rating: Option<i32>,
    pub include_rejects: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XmpExportResult {
    pub exported_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectCleanupRequest {
    pub source_root: Option<String>,
    pub rel_dir: Option<String>,
    pub include_subfolders: Option<bool>,
    pub asset_ids: Option<Vec<i64>>,
    pub include_raw_jpg_pairs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectCleanupResult {
    pub deleted_count: usize,
    pub paired_extra_count: usize,
    pub freed_bytes: i64,
    pub failed_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDto {
    pub id: i64,
    pub name: String,
    pub photo_count: i64,
    pub star4plus_count: i64,
    pub cover_thumb_url: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitOverviewDto {
    pub total_portrait_count: i64,
    pub raw_portrait_count: i64,
    pub star4plus_portrait_count: i64,
    pub closed_eye_count: i64,
    pub persons: Vec<PersonDto>,
    pub recent_portraits: Vec<CullingAssetDto>,
}

#[tauri::command]
pub fn set_scan_source_role(
    state: State<'_, AppState>,
    source_id: i64,
    role: String,
) -> Result<(), String> {
    state.db.set_scan_source_role(source_id, &role)
}

#[tauri::command]
pub fn list_folder_nodes(
    state: State<'_, AppState>,
    role_filter: Option<String>,
) -> Result<Vec<FolderNodeDto>, String> {
    let sources = state.db.list_scan_sources()?;
    let mut source_map: HashMap<String, (i64, String, String, String)> = HashMap::new();
    for s in &sources {
        if let Some(rf) = role_filter.as_deref() {
            if rf != "all" && s.source_role != rf {
                continue;
            }
        }
        source_map.insert(
            s.path_or_id.clone(),
            (
                s.id,
                s.source_type.clone(),
                s.source_role.clone(),
                s.display_name.clone(),
            ),
        );
    }

    state.db.with_read_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT COALESCE(a.source_root, ''),
                    COALESCE(a.rel_dir, ''),
                    COUNT(*) AS total_cnt,
                    SUM(CASE WHEN a.media_type = 'image' THEN 1 ELSE 0 END) AS img_cnt,
                    SUM(CASE WHEN (COALESCE(a.media_subtypes, 0) & ?1) != 0 THEN 1 ELSE 0 END) AS raw_cnt,
                    COALESCE(SUM(a.file_size), 0) AS total_bytes,
                    SUM(CASE WHEN c.asset_id IS NOT NULL THEN 1 ELSE 0 END) AS culled_cnt,
                    SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 5 THEN 1 ELSE 0 END) AS star5_cnt,
                    SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 4 THEN 1 ELSE 0 END) AS star4_cnt,
                    SUM(CASE WHEN COALESCE(c.pick_flag, 0) < 0 THEN 1 ELSE 0 END) AS reject_cnt,
                    MAX(COALESCE(a.taken_at, a.mtime)) AS latest_ts,
                    MAX(CASE WHEN a.media_type = 'image' THEN a.id ELSE NULL END) AS cover_id
             FROM assets a
             LEFT JOIN asset_culling c ON c.asset_id = a.id
             WHERE a.deleted_at IS NULL
             GROUP BY COALESCE(a.source_root, ''), COALESCE(a.rel_dir, '')
             ORDER BY latest_ts DESC",
        )?;

        let rows = stmt
            .query_map(params![SUBTYPE_RAW as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<i64>>(6)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(9)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(10)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(11)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut nodes: Vec<FolderNodeDto> = Vec::new();
        // 按数据源汇总根节点（含所有子目录）+ 各个非空子目录节点
        let mut root_agg: BTreeMap<String, FolderNodeDto> = BTreeMap::new();

        for (
            source_root,
            rel_dir,
            total_cnt,
            img_cnt,
            raw_cnt,
            total_bytes,
            culled_cnt,
            star5_cnt,
            star4_cnt,
            reject_cnt,
            latest_ts,
            cover_id,
        ) in rows
        {
            let Some((source_id, source_type, source_role, source_name)) =
                source_map.get(&source_root)
            else {
                continue;
            };

            let cover_url = cover_id.map(crate::protocol::thumb::thumb_url);

            let entry = root_agg
                .entry(source_root.clone())
                .or_insert_with(|| FolderNodeDto {
                    source_id: *source_id,
                    source_type: source_type.clone(),
                    source_role: source_role.clone(),
                    source_name: source_name.clone(),
                    source_root: source_root.clone(),
                    rel_dir: String::new(),
                    display_name: source_name.clone(),
                    is_source_root: true,
                    total_count: 0,
                    image_count: 0,
                    raw_count: 0,
                    total_bytes: 0,
                    culled_count: 0,
                    star5_count: 0,
                    star4_count: 0,
                    reject_count: 0,
                    latest_taken_at: 0,
                    cover_thumb_url: None,
                });
            entry.total_count += total_cnt;
            entry.image_count += img_cnt;
            entry.raw_count += raw_cnt;
            entry.total_bytes += total_bytes;
            entry.culled_count += culled_cnt;
            entry.star5_count += star5_cnt;
            entry.star4_count += star4_cnt;
            entry.reject_count += reject_cnt;
            if latest_ts > entry.latest_taken_at {
                entry.latest_taken_at = latest_ts;
                if cover_url.is_some() {
                    entry.cover_thumb_url = cover_url.clone();
                }
            } else if entry.cover_thumb_url.is_none() {
                entry.cover_thumb_url = cover_url.clone();
            }

            if !rel_dir.is_empty() {
                let leaf_name = rel_dir
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&rel_dir)
                    .to_string();
                nodes.push(FolderNodeDto {
                    source_id: *source_id,
                    source_type: source_type.clone(),
                    source_role: source_role.clone(),
                    source_name: source_name.clone(),
                    source_root: source_root.clone(),
                    rel_dir,
                    display_name: leaf_name,
                    is_source_root: false,
                    total_count: total_cnt,
                    image_count: img_cnt,
                    raw_count: raw_cnt,
                    total_bytes,
                    culled_count: culled_cnt,
                    star5_count: star5_cnt,
                    star4_count: star4_cnt,
                    reject_count: reject_cnt,
                    latest_taken_at: latest_ts,
                    cover_thumb_url: cover_url,
                });
            }
        }

        let mut all_nodes: Vec<FolderNodeDto> = root_agg.into_values().collect();
        all_nodes.extend(nodes);
        // 摄影目录优先，再按最新拍摄时间倒序
        all_nodes.sort_by(|a, b| {
            let role_a = if a.source_role == "studio" { 0 } else { 1 };
            let role_b = if b.source_role == "studio" { 0 } else { 1 };
            role_a
                .cmp(&role_b)
                .then_with(|| a.source_root.cmp(&b.source_root))
                .then_with(|| b.is_source_root.cmp(&a.is_source_root))
                .then_with(|| b.latest_taken_at.cmp(&a.latest_taken_at))
        });

        Ok(all_nodes)
    })
}

fn build_scope_conditions(
    source_root: Option<&str>,
    rel_dir: Option<&str>,
    include_subfolders: bool,
    conditions: &mut Vec<String>,
    bind_values: &mut Vec<Value>,
) {
    // 摄影选片全链路仅面向标记为「摄影目录 (studio)」的数据源，隔离日常图库与系统相册
    conditions.push(
        "EXISTS (SELECT 1 FROM scan_sources s WHERE s.path_or_id = a.source_root AND COALESCE(s.source_role, 'daily') = 'studio')".to_string(),
    );
    if let Some(root) = source_root.map(str::trim).filter(|s| !s.is_empty()) {
        let p = bind_values.len() + 1;
        bind_values.push(Value::Text(root.to_string()));
        conditions.push(format!("a.source_root = ?{p}"));
    }
    if let Some(dir) = rel_dir.map(str::trim) {
        if !dir.is_empty() {
            if include_subfolders {
                // 使用 ASCII 范围比较替代 LIKE，杜绝 '_'/'%' 通配符跨目录误选误删，同时命中 idx_assets_folder 索引
                // ASCII '/' = 47, '0' = 48，故 [dir + "/", dir + "0") 精确覆盖 dir 的全部直接/嵌套子目录
                let p1 = bind_values.len() + 1;
                bind_values.push(Value::Text(dir.to_string()));
                let p2 = bind_values.len() + 1;
                bind_values.push(Value::Text(format!("{dir}/")));
                let p3 = bind_values.len() + 1;
                bind_values.push(Value::Text(format!("{dir}0")));
                conditions.push(format!(
                    "(COALESCE(a.rel_dir, '') = ?{p1} OR (COALESCE(a.rel_dir, '') >= ?{p2} AND COALESCE(a.rel_dir, '') < ?{p3}))"
                ));
            } else {
                let p1 = bind_values.len() + 1;
                bind_values.push(Value::Text(dir.to_string()));
                conditions.push(format!("COALESCE(a.rel_dir, '') = ?{p1}"));
            }
        }
    }
}

#[tauri::command]
pub async fn run_folder_culling(
    state: State<'_, AppState>,
    request: CullingRunRequest,
) -> Result<CullingRunResult, String> {
    let guard = state.begin_task()?;
    let db = state.db.clone();
    let thumb_dir = state.thumb_cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        run_folder_culling_sync(&db, &thumb_dir, request)
    })
    .await
    .map_err(|e| format!("选片任务执行失败: {e}"))?
}

struct CullingCandidate {
    asset_id: i64,
    source_type: String,
    external_id: String,
    is_cloud_only: bool,
    is_raw: bool,
    aesthetic_score: Option<f32>,
    overall_score: Option<f32>,
    has_face: bool,
    face_quality: Option<f32>,
    has_closed_eye: bool,
    has_smile: bool,
    is_utility: bool,
    is_group_member: bool,
    is_group_best: bool,
    tags: Vec<String>,
}

fn run_folder_culling_sync(
    db: &crate::db::Database,
    thumb_cache_dir: &Path,
    req: CullingRunRequest,
) -> Result<CullingRunResult, String> {
    let started = std::time::Instant::now();
    let include_subfolders = req.include_subfolders.unwrap_or(true);
    let only_unrated = req.only_unrated.unwrap_or(false);
    let limit = req.limit.unwrap_or(1500).clamp(1, 5000) as i64;

    let mut conditions = vec![
        "a.deleted_at IS NULL".to_string(),
        "a.media_type = 'image'".to_string(),
    ];
    let mut bind_values: Vec<Value> = Vec::new();
    build_scope_conditions(
        req.source_root.as_deref(),
        req.rel_dir.as_deref(),
        include_subfolders,
        &mut conditions,
        &mut bind_values,
    );
    if only_unrated {
        conditions.push("c.asset_id IS NULL".to_string());
    }

    let limit_idx = bind_values.len() + 1;
    let sql = format!(
        "SELECT a.id, a.source_type, a.external_id, a.is_cloud_only,
                COALESCE(a.media_subtypes, 0),
                an.aesthetic_score, an.overall_score,
                COALESCE(an.has_face, 0), an.face_quality,
                COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
                COALESCE(an.is_utility, 0),
                EXISTS(SELECT 1 FROM asset_groups g WHERE g.asset_id = a.id) AS in_group,
                EXISTS(SELECT 1 FROM asset_groups g WHERE g.asset_id = a.id AND g.is_recommended = 1) AS is_best,
                (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS tags_json
         FROM assets a
         LEFT JOIN asset_analysis an ON an.asset_id = a.id
         LEFT JOIN asset_culling c ON c.asset_id = a.id
         WHERE {}
         ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC
         LIMIT ?{limit_idx}",
        conditions.join(" AND ")
    );

    let candidates: Vec<CullingCandidate> = db.with_read_conn(|conn| {
        let mut full_params = bind_values;
        full_params.push(Value::Integer(limit));
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(full_params.iter()), |r| {
                let subtypes = r.get::<_, i64>(4)? as u32;
                let tags_raw: String = r.get::<_, Option<String>>(14)?.unwrap_or_else(|| "[]".into());
                let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
                Ok(CullingCandidate {
                    asset_id: r.get(0)?,
                    source_type: r.get(1)?,
                    external_id: r.get(2)?,
                    is_cloud_only: r.get::<_, i32>(3)? != 0,
                    is_raw: (subtypes & SUBTYPE_RAW) != 0,
                    aesthetic_score: r.get(5)?,
                    overall_score: r.get(6)?,
                    has_face: r.get::<_, i32>(7)? != 0,
                    face_quality: r.get(8)?,
                    has_closed_eye: r.get::<_, i32>(9)? != 0,
                    has_smile: r.get::<_, i32>(10)? != 0,
                    is_utility: r.get::<_, i32>(11)? != 0,
                    is_group_member: r.get::<_, i32>(12)? != 0,
                    is_group_best: r.get::<_, i32>(13)? != 0,
                    tags,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })?;

    let mut skipped_cloud = 0usize;
    let local_candidates: Vec<&CullingCandidate> = candidates
        .iter()
        .filter(|c| {
            if c.is_cloud_only {
                skipped_cloud += 1;
                false
            } else {
                true
            }
        })
        .collect();

    let preset = req.theme_preset.clone();

    struct ComputedCullingRow {
        asset_id: i64,
        theme: PhotoTheme,
        ai_rating: i32,
        pick_flag: i32,
        quality_score: f32,
        subject_sharpness: f32,
        global_sharpness: f32,
        highlight_clip_pct: f32,
        shadow_clip_pct: f32,
        reasons_json: String,
        detected_face: Option<(f32, bool, bool)>, // (face_quality, has_closed_eye, has_smile)
    }

    let computed: Vec<ComputedCullingRow> = local_candidates
        .par_iter()
        .filter_map(|cand| {
            // 优先复用已落盘的 1024px 高清缩略图缓存，避免重复解码 RAW 原图
            let hd_cache = crate::protocol::thumb::thumb_hd_cache_file(thumb_cache_dir, cand.asset_id);
            let bytes = std::fs::read(&hd_cache).ok().or_else(|| {
                if cand.source_type == "local" {
                    platform::decode_local_thumbnail(&cand.external_id, 640).ok()
                } else {
                    crate::ffi::swift_bridge::fetch_photokit_thumbnail(&cand.external_id, 640, false).ok()
                }
            })?;
            let img = image::load_from_memory(&bytes).ok()?;
            let optical = analyze_optical_metrics(&img);

            // 对尚未完成全库 Vision 扫描的新导入 RAW/照片，直接复用当前 640px 预览补做人脸与闭眼检测
            let mut has_face = cand.has_face;
            let mut face_quality = cand.face_quality;
            let mut has_closed_eye = cand.has_closed_eye;
            let mut has_smile = cand.has_smile;
            let mut detected_face = None;
            if !cand.has_face && cand.aesthetic_score.is_none() {
                if let Ok(face) = platform::analyze_faces(&bytes) {
                    if face.has_face {
                        has_face = true;
                        face_quality = Some(face.face_quality);
                        has_closed_eye = face.has_closed_eye;
                        has_smile = face.has_smile;
                        detected_face = Some((face.face_quality, face.has_closed_eye, face.has_smile));
                    }
                }
            }

            let theme = detect_photo_theme(
                &cand.tags,
                has_face,
                optical.mean_luma,
                preset.as_deref(),
            );
            let decision = evaluate_culling(&CullingInput {
                asset_id: cand.asset_id,
                theme,
                subject_sharpness: optical.subject_sharpness,
                global_sharpness: optical.global_sharpness,
                highlight_clip_pct: optical.highlight_clip_pct,
                shadow_clip_pct: optical.shadow_clip_pct,
                aesthetic_score: cand.aesthetic_score,
                overall_score: cand.overall_score,
                has_face,
                face_quality,
                has_closed_eye,
                has_smile,
                is_utility: cand.is_utility,
                is_raw: cand.is_raw,
                is_group_member: cand.is_group_member,
                is_group_best: cand.is_group_best,
            });
            let reasons_json =
                serde_json::to_string(&decision.reasons).unwrap_or_else(|_| "[]".into());
            Some(ComputedCullingRow {
                asset_id: decision.asset_id,
                theme: decision.theme,
                ai_rating: decision.ai_rating,
                pick_flag: decision.pick_flag,
                quality_score: decision.quality_score,
                subject_sharpness: optical.subject_sharpness,
                global_sharpness: optical.global_sharpness,
                highlight_clip_pct: optical.highlight_clip_pct,
                shadow_clip_pct: optical.shadow_clip_pct,
                reasons_json,
                detected_face,
            })
        })
        .collect();

    let now = Utc::now().timestamp();
    let mut star5_count = 0usize;
    let mut star4_count = 0usize;
    let mut reject_count = 0usize;

    db.with_conn(|conn| {
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO asset_culling (
                    asset_id, photo_theme, ai_rating, pick_flag, quality_score,
                    subject_sharpness, global_sharpness, highlight_clip_pct, shadow_clip_pct,
                    culling_reasons, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(asset_id) DO UPDATE SET
                    photo_theme = excluded.photo_theme,
                    ai_rating = excluded.ai_rating,
                    pick_flag = CASE
                        WHEN asset_culling.pick_locked != 0 OR asset_culling.user_rating IS NOT NULL THEN asset_culling.pick_flag
                        ELSE excluded.pick_flag
                    END,
                    quality_score = excluded.quality_score,
                    subject_sharpness = excluded.subject_sharpness,
                    global_sharpness = excluded.global_sharpness,
                    highlight_clip_pct = excluded.highlight_clip_pct,
                    shadow_clip_pct = excluded.shadow_clip_pct,
                    culling_reasons = excluded.culling_reasons,
                    updated_at = excluded.updated_at",
            )?;
            let mut face_stmt = tx.prepare_cached(
                "INSERT INTO asset_analysis (asset_id, has_face, face_quality, has_closed_eye, has_smile)
                 VALUES (?1, 1, ?2, ?3, ?4)
                 ON CONFLICT(asset_id) DO UPDATE SET
                    has_face = 1,
                    face_quality = COALESCE(excluded.face_quality, asset_analysis.face_quality),
                    has_closed_eye = excluded.has_closed_eye,
                    has_smile = excluded.has_smile",
            )?;
            for row in &computed {
                if row.ai_rating == 5 {
                    star5_count += 1;
                } else if row.ai_rating == 4 {
                    star4_count += 1;
                }
                if row.pick_flag < 0 {
                    reject_count += 1;
                }
                stmt.execute(params![
                    row.asset_id,
                    row.theme.as_str(),
                    row.ai_rating,
                    row.pick_flag,
                    row.quality_score,
                    row.subject_sharpness,
                    row.global_sharpness,
                    row.highlight_clip_pct,
                    row.shadow_clip_pct,
                    row.reasons_json,
                    now
                ])?;
                if let Some((fq, closed_eye, smile)) = row.detected_face {
                    face_stmt.execute(params![
                        row.asset_id,
                        fq,
                        if closed_eye { 1 } else { 0 },
                        if smile { 1 } else { 0 }
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    })?;

    Ok(CullingRunResult {
        processed_count: computed.len(),
        star5_count,
        star4_count,
        reject_count,
        skipped_cloud_count: skipped_cloud,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn map_culling_asset_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CullingAssetDto> {
    let id: i64 = r.get(0)?;
    let subtypes = r.get::<_, i64>(10)? as u32;
    let ai_rating: Option<i32> = r.get(14)?;
    let user_rating: Option<i32> = r.get(15)?;
    let effective_rating = user_rating.or(ai_rating).unwrap_or(0);
    let reasons_raw: String = r.get::<_, Option<String>>(22)?.unwrap_or_else(|| "[]".into());
    let reasons: Vec<String> = serde_json::from_str(&reasons_raw).unwrap_or_default();
    let tags_raw: String = r.get::<_, Option<String>>(27)?.unwrap_or_else(|| "[]".into());
    let content_tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();

    let base_thumb = crate::protocol::thumb::thumb_url(id);
    let hd_thumb = format!("{base_thumb}?size=hd");

    Ok(CullingAssetDto {
        id,
        source_type: r.get(1)?,
        source_root: r.get(2)?,
        rel_dir: r.get(3)?,
        external_id: r.get(4)?,
        filename: r.get(5)?,
        format_ext: r.get(6)?,
        file_size: r.get(7)?,
        taken_at: r.get(8)?,
        width: r.get(9)?,
        height: r.get(11)?,
        is_raw: (subtypes & SUBTYPE_RAW) != 0,
        is_cloud_only: r.get::<_, i32>(12)? != 0,
        content_id: r.get(13)?,
        thumb_url: base_thumb,
        hd_thumb_url: hd_thumb,
        photo_theme: r.get::<_, Option<String>>(16)?.unwrap_or_else(|| "general".into()),
        ai_rating,
        user_rating,
        effective_rating,
        pick_flag: r.get::<_, Option<i32>>(17)?.unwrap_or(0),
        quality_score: r.get(18)?,
        subject_sharpness: r.get(19)?,
        global_sharpness: r.get(20)?,
        highlight_clip_pct: r.get(21)?,
        shadow_clip_pct: r.get(23)?,
        reasons,
        has_face: r.get::<_, i32>(24)? != 0,
        has_closed_eye: r.get::<_, i32>(25)? != 0,
        has_smile: r.get::<_, i32>(26)? != 0,
        xmp_synced_at: r.get(28)?,
        content_tags,
    })
}

const CULLING_SELECT_BASE: &str =
    "a.id, a.source_type, COALESCE(a.source_root, ''), COALESCE(a.rel_dir, ''),
     a.external_id, a.filename, COALESCE(a.format_ext, ''), a.file_size,
     COALESCE(a.taken_at, a.mtime), a.width, COALESCE(a.media_subtypes, 0),
     a.height, a.is_cloud_only, a.content_id,
     c.ai_rating, c.user_rating,";

const CULLING_SELECT_TAIL: &str =
    "c.pick_flag, c.quality_score, c.subject_sharpness, c.global_sharpness,
     c.highlight_clip_pct, c.culling_reasons, c.shadow_clip_pct,
     COALESCE(an.has_face, 0), COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
     (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS tags_json,
     c.xmp_synced_at";

fn build_culling_select_sql(theme_expr: &str, where_sql: &str, order_sql: &str, limit_clause: &str) -> String {
    format!(
        "SELECT {CULLING_SELECT_BASE} {theme_expr}, {CULLING_SELECT_TAIL}
         FROM assets a
         LEFT JOIN asset_culling c ON c.asset_id = a.id
         LEFT JOIN asset_analysis an ON an.asset_id = a.id
         WHERE {where_sql}
         {order_sql}
         {limit_clause}"
    )
}

#[tauri::command]
pub fn query_culling_assets(
    state: State<'_, AppState>,
    filter: CullingQueryFilter,
) -> Result<CullingPageDto, String> {
    let include_subfolders = filter.include_subfolders.unwrap_or(true);

    // 1. 先按目录范围统计全量 Summary（不受当前星级/留用过滤影响，方便顶部计数器实时展示）
    let mut scope_conds = vec![
        "a.deleted_at IS NULL".to_string(),
        "a.media_type = 'image'".to_string(),
    ];
    let mut scope_binds: Vec<Value> = Vec::new();
    build_scope_conditions(
        filter.source_root.as_deref(),
        filter.rel_dir.as_deref(),
        include_subfolders,
        &mut scope_conds,
        &mut scope_binds,
    );

    let summary_sql = format!(
        "SELECT
            COUNT(*),
            SUM(CASE WHEN (COALESCE(a.media_subtypes, 0) & {}) != 0 THEN 1 ELSE 0 END),
            SUM(CASE WHEN c.asset_id IS NOT NULL THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.pick_flag, 0) > 0 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.pick_flag, 0) < 0 THEN 1 ELSE 0 END),
            COALESCE(SUM(CASE WHEN COALESCE(c.pick_flag, 0) < 0 THEN a.file_size ELSE 0 END), 0),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 5 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 4 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 3 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 2 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 1 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) = 0 THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.photo_theme, 'general') = 'portrait' THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.photo_theme, 'general') = 'landscape' THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.photo_theme, 'general') = 'animal' THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.photo_theme, 'general') = 'night' THEN 1 ELSE 0 END),
            SUM(CASE WHEN COALESCE(c.photo_theme, 'general') NOT IN ('portrait', 'landscape', 'animal', 'night') THEN 1 ELSE 0 END)
         FROM assets a
         LEFT JOIN asset_culling c ON c.asset_id = a.id
         WHERE {}",
        SUBTYPE_RAW,
        scope_conds.join(" AND ")
    );

    // 2. 叠加筛选条件查询列表
    let mut list_conds = scope_conds.clone();
    let mut list_binds = scope_binds.clone();

    if filter.only_raw.unwrap_or(false) {
        list_conds.push(format!("(COALESCE(a.media_subtypes, 0) & {}) != 0", SUBTYPE_RAW));
    }

    if let Some(theme) = filter.theme.as_deref() {
        if !theme.is_empty() && theme != "all" {
            let p = list_binds.len() + 1;
            list_binds.push(Value::Text(theme.to_string()));
            list_conds.push(format!("COALESCE(c.photo_theme, 'general') = ?{p}"));
        }
    }

    match filter.filter_mode.as_deref().unwrap_or("all") {
        "picks" => list_conds.push("COALESCE(c.pick_flag, 0) > 0".into()),
        "rejects" => list_conds.push("COALESCE(c.pick_flag, 0) < 0".into()),
        "star5" => list_conds.push("COALESCE(c.user_rating, c.ai_rating, 0) = 5".into()),
        "star4plus" => list_conds.push("COALESCE(c.user_rating, c.ai_rating, 0) >= 4".into()),
        "star3plus" => list_conds.push("COALESCE(c.user_rating, c.ai_rating, 0) >= 3".into()),
        "unrated" => list_conds.push("COALESCE(c.user_rating, c.ai_rating, 0) = 0".into()),
        _ => {}
    }

    let order_sql = match filter.sort_by.as_deref().unwrap_or("date_desc") {
        "date_asc" => "ORDER BY COALESCE(a.taken_at, a.mtime) ASC, a.id ASC",
        "rating_desc" => "ORDER BY COALESCE(c.user_rating, c.ai_rating, 0) DESC, COALESCE(c.quality_score, 0) DESC, a.id DESC",
        "sharpness_desc" => "ORDER BY COALESCE(c.subject_sharpness, 0) DESC, a.id DESC",
        "filename_asc" => "ORDER BY a.filename ASC, a.id ASC",
        _ => "ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC",
    };

    let limit_i64 = filter.limit.unwrap_or(300).clamp(1, 2000) as i64;
    let offset_i64 = filter.offset.unwrap_or(0) as i64;
    let where_list = list_conds.join(" AND ");

    let count_sql = format!(
        "SELECT COUNT(*) FROM assets a LEFT JOIN asset_culling c ON c.asset_id = a.id WHERE {where_list}"
    );
    let limit_idx = list_binds.len() + 1;
    let offset_idx = list_binds.len() + 2;
    let list_sql = build_culling_select_sql(
        "c.photo_theme",
        &where_list,
        order_sql,
        &format!("LIMIT ?{limit_idx} OFFSET ?{offset_idx}"),
    );

    state.db.with_read_conn(|conn| {
        let summary = conn.query_row(
            &summary_sql,
            params_from_iter(scope_binds.iter()),
            |r| {
                Ok(CullingSummaryDto {
                    total_count: r.get(0)?,
                    raw_count: r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    culled_count: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    picks_count: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    rejects_count: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    reject_bytes: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                    star5_count: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
                    star4_count: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                    star3_count: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                    star2_count: r.get::<_, Option<i64>>(9)?.unwrap_or(0),
                    star1_count: r.get::<_, Option<i64>>(10)?.unwrap_or(0),
                    unrated_count: r.get::<_, Option<i64>>(11)?.unwrap_or(0),
                    portrait_count: r.get::<_, Option<i64>>(12)?.unwrap_or(0),
                    landscape_count: r.get::<_, Option<i64>>(13)?.unwrap_or(0),
                    animal_count: r.get::<_, Option<i64>>(14)?.unwrap_or(0),
                    night_count: r.get::<_, Option<i64>>(15)?.unwrap_or(0),
                    other_theme_count: r.get::<_, Option<i64>>(16)?.unwrap_or(0),
                })
            },
        )?;

        let total_count: i64 =
            conn.query_row(&count_sql, params_from_iter(list_binds.iter()), |r| r.get(0))?;

        let mut full_params = list_binds;
        full_params.push(Value::Integer(limit_i64));
        full_params.push(Value::Integer(offset_i64));

        let mut stmt = conn.prepare(&list_sql)?;
        let items = stmt
            .query_map(params_from_iter(full_params.iter()), map_culling_asset_row)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(CullingPageDto {
            items,
            total_count,
            summary,
        })
    })
}

#[tauri::command]
pub fn update_asset_culling(
    state: State<'_, AppState>,
    asset_ids: Vec<i64>,
    user_rating: Option<i32>,
    pick_flag: Option<i32>,
    photo_theme: Option<String>,
) -> Result<usize, String> {
    let _guard = state.begin_task()?;
    if asset_ids.is_empty() {
        return Ok(0);
    }
    let now = Utc::now().timestamp();
    let clamped_rating = user_rating.map(|r| r.clamp(0, 5));
    let clamped_flag = pick_flag.map(|f| f.clamp(-1, 1));
    let theme_norm = photo_theme.as_deref().and_then(|t| PhotoTheme::from_preset(Some(t))).map(|t| t.as_str().to_string());

    state.db.with_conn(|conn| {
        let tx = conn.transaction()?;
        let mut changed = 0usize;
        {
            // 当用户手动标记留用/废片（?4 非空）时仅置位 pick_locked，不覆盖 user_rating，避免未评星资产被锁死为 0
            let mut stmt = tx.prepare_cached(
                "INSERT INTO asset_culling (asset_id, photo_theme, user_rating, pick_flag, pick_locked, updated_at)
                 VALUES (?1, COALESCE(?2, 'general'), ?3, COALESCE(?4, 0), CASE WHEN ?4 IS NOT NULL THEN 1 ELSE 0 END, ?5)
                 ON CONFLICT(asset_id) DO UPDATE SET
                    photo_theme = COALESCE(?2, asset_culling.photo_theme),
                    user_rating = COALESCE(?3, asset_culling.user_rating),
                    pick_flag = COALESCE(?4, asset_culling.pick_flag),
                    pick_locked = CASE
                        WHEN ?4 IS NOT NULL THEN 1
                        ELSE asset_culling.pick_locked
                    END,
                    updated_at = excluded.updated_at",
            )?;
            for id in &asset_ids {
                changed += stmt.execute(params![id, theme_norm, clamped_rating, clamped_flag, now])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    })
}

#[tauri::command]
pub async fn export_culling_xmp(
    state: State<'_, AppState>,
    request: XmpExportRequest,
) -> Result<XmpExportResult, String> {
    let guard = state.begin_task()?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        export_culling_xmp_sync(&db, request)
    })
    .await
    .map_err(|e| format!("XMP 导出失败: {e}"))?
}

fn export_culling_xmp_sync(
    db: &crate::db::Database,
    request: XmpExportRequest,
) -> Result<XmpExportResult, String> {
    let min_rating = request.min_rating.unwrap_or(1).clamp(0, 5);
    let include_rejects = request.include_rejects.unwrap_or(true);
    let include_subfolders = request.include_subfolders.unwrap_or(true);

    let rows: Vec<(i64, String, String, i32, i32)> = db.with_read_conn(|conn| {
        let mut conds = vec![
            "a.deleted_at IS NULL".to_string(),
            "a.media_type = 'image'".to_string(),
            "c.asset_id IS NOT NULL".to_string(),
        ];
        let mut binds: Vec<Value> = Vec::new();
        if let Some(ids) = request.asset_ids.as_ref().filter(|v| !v.is_empty()) {
            let p = binds.len() + 1;
            binds.push(Value::Text(serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())));
            conds.push(format!("a.id IN (SELECT value FROM json_each(?{p}))"));
        } else {
            build_scope_conditions(
                request.source_root.as_deref(),
                request.rel_dir.as_deref(),
                include_subfolders,
                &mut conds,
                &mut binds,
            );
        }

        let sql = format!(
            "SELECT a.id, a.source_type, a.external_id,
                    COALESCE(c.user_rating, c.ai_rating, 0),
                    COALESCE(c.pick_flag, 0)
             FROM assets a
             JOIN asset_culling c ON c.asset_id = a.id
             WHERE {}",
            conds.join(" AND ")
        );
        let mut stmt = conn.prepare(&sql)?;
        let items = stmt
            .query_map(params_from_iter(binds.iter()), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(items)
    })?;

    let mut exported_ids = Vec::new();
    let mut skipped_count = 0usize;
    let mut failed_count = 0usize;

    for (id, source_type, external_id, rating, pick_flag) in rows {
        if source_type != "local" {
            skipped_count += 1;
            continue;
        }
        let qualifies = (rating >= min_rating) || (include_rejects && pick_flag < 0);
        if !qualifies {
            skipped_count += 1;
            continue;
        }
        let path = Path::new(&external_id);
        if !path.exists() {
            failed_count += 1;
            continue;
        }
        match write_xmp_sidecar(path, rating, pick_flag) {
            Ok(_) => exported_ids.push(id),
            Err(_) => failed_count += 1,
        }
    }

    if !exported_ids.is_empty() {
        let now = Utc::now().timestamp();
        let _ = db.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "UPDATE asset_culling SET xmp_synced_at = ?1 WHERE asset_id = ?2",
                )?;
                for id in &exported_ids {
                    stmt.execute(params![now, id])?;
                }
            }
            tx.commit()?;
            Ok(())
        });
    }

    Ok(XmpExportResult {
        exported_count: exported_ids.len(),
        skipped_count,
        failed_count,
    })
}

#[tauri::command]
pub async fn cleanup_culling_rejects(
    state: State<'_, AppState>,
    request: RejectCleanupRequest,
) -> Result<RejectCleanupResult, String> {
    let guard = state.begin_task()?;
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        cleanup_culling_rejects_sync(&app_state, request)
    })
    .await
    .map_err(|e| format!("清理废片失败: {e}"))?
}

fn cleanup_culling_rejects_sync(
    state: &AppState,
    request: RejectCleanupRequest,
) -> Result<RejectCleanupResult, String> {
    let include_subfolders = request.include_subfolders.unwrap_or(true);

    // 1. 查出待清理废片（仅本地文件安全移入回收站）
    let primary_targets: Vec<(i64, String, String, i64, bool, Option<String>)> =
        state.db.with_read_conn(|conn| {
            let mut conds = vec![
                "a.deleted_at IS NULL".to_string(),
                "a.source_type = 'local'".to_string(),
            ];
            let mut binds: Vec<Value> = Vec::new();

            if let Some(ids) = request.asset_ids.as_ref().filter(|v| !v.is_empty()) {
                let p = binds.len() + 1;
                binds.push(Value::Text(serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())));
                conds.push(format!("a.id IN (SELECT value FROM json_each(?{p}))"));
            } else {
                conds.push("COALESCE(c.pick_flag, 0) < 0".to_string());
                build_scope_conditions(
                    request.source_root.as_deref(),
                    request.rel_dir.as_deref(),
                    include_subfolders,
                    &mut conds,
                    &mut binds,
                );
            }

            let sql = format!(
                "SELECT a.id, a.external_id, a.source_type, a.file_size, a.is_cloud_only, a.content_id
                 FROM assets a
                 LEFT JOIN asset_culling c ON c.asset_id = a.id
                 WHERE {}",
                conds.join(" AND ")
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map(params_from_iter(binds.iter()), |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get::<_, i32>(4)? != 0,
                        r.get(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;

    let mut target_map: HashMap<i64, (String, String, i64, bool)> = HashMap::new();
    let mut pair_content_ids: HashSet<String> = HashSet::new();
    for (id, ext_id, src_type, size, is_cloud, content_id) in primary_targets {
        target_map.insert(id, (ext_id, src_type, size, is_cloud));
        if request.include_raw_jpg_pairs {
            if let Some(cid) = content_id.filter(|s| s.starts_with("raw:")) {
                pair_content_ids.insert(cid);
            }
        }
    }

    // 2. 若开启 RAW+JPG 成对联动清理，自动补齐同目录同名配对文件
    let mut paired_extra_count = 0usize;
    if request.include_raw_jpg_pairs && !pair_content_ids.is_empty() {
        let paired_rows: Vec<(i64, String, String, i64, bool)> = state.db.with_read_conn(|conn| {
            let cids_json = serde_json::to_string(&pair_content_ids).unwrap_or_else(|_| "[]".into());
            let mut stmt = conn.prepare(
                "SELECT id, external_id, source_type, file_size, is_cloud_only
                 FROM assets
                 WHERE deleted_at IS NULL
                   AND source_type = 'local'
                   AND content_id IN (SELECT value FROM json_each(?1))",
            )?;
            let rows = stmt
                .query_map(params![cids_json], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get::<_, i32>(4)? != 0,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;

        for (id, ext_id, src_type, size, is_cloud) in paired_rows {
            if !target_map.contains_key(&id) {
                target_map.insert(id, (ext_id, src_type, size, is_cloud));
                paired_extra_count += 1;
            }
        }
    }

    let mut deleted_entries: Vec<(i64, String, String, i64, bool)> = Vec::new();
    let mut failed_ids: Vec<i64> = Vec::new();
    let mut freed_bytes = 0i64;

    for (id, (ext_id, src_type, size, is_cloud)) in target_map {
        match platform::move_to_trash(Path::new(&ext_id)) {
            Ok(_) => {
                freed_bytes += size;
                deleted_entries.push((id, ext_id, src_type, size, is_cloud));
            }
            Err(_) => {
                failed_ids.push(id);
            }
        }
    }

    if !deleted_entries.is_empty() {
        state
            .db
            .mark_assets_deleted(&deleted_entries, "culling_rejects")?;
        crate::commands::storage::schedule(state, true);
    }

    Ok(RejectCleanupResult {
        deleted_count: deleted_entries.len(),
        paired_extra_count,
        freed_bytes,
        failed_ids,
    })
}

#[tauri::command]
pub fn list_persons(state: State<'_, AppState>) -> Result<Vec<PersonDto>, String> {
    state.db.with_read_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.cover_asset_id, p.updated_at,
                    COUNT(DISTINCT a.id) AS photo_cnt,
                    COUNT(DISTINCT CASE WHEN a.id IS NOT NULL AND COALESCE(c.user_rating, c.ai_rating, 0) >= 4 THEN a.id END) AS star4_cnt
             FROM persons p
             LEFT JOIN asset_faces af ON af.person_id = p.id
             LEFT JOIN assets a ON a.id = af.asset_id AND a.deleted_at IS NULL
             LEFT JOIN asset_culling c ON c.asset_id = a.id
             WHERE COALESCE(p.hidden, 0) = 0
             GROUP BY p.id
             ORDER BY photo_cnt DESC, p.updated_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let cover_id: Option<i64> = r.get(2)?;
                Ok(PersonDto {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    cover_thumb_url: cover_id.map(crate::protocol::thumb::thumb_url),
                    updated_at: r.get(3)?,
                    photo_count: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    star4plus_count: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

#[tauri::command]
pub fn rename_person(
    state: State<'_, AppState>,
    person_id: i64,
    name: String,
) -> Result<(), String> {
    let _guard = state.begin_task()?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("人物名称不能为空".into());
    }
    let now = Utc::now().timestamp();
    state.db.with_conn(|conn| {
        conn.execute(
            "UPDATE persons SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![trimmed, now, person_id],
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn merge_persons(
    state: State<'_, AppState>,
    source_person_id: i64,
    target_person_id: i64,
) -> Result<(), String> {
    let _guard = state.begin_task()?;
    if source_person_id == target_person_id {
        return Ok(());
    }
    let now = Utc::now().timestamp();
    state.db.with_conn(|conn| {
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE asset_faces SET person_id = ?1 WHERE person_id = ?2",
            params![target_person_id, source_person_id],
        )?;
        tx.execute("DELETE FROM persons WHERE id = ?1", params![source_person_id])?;
        tx.execute(
            "UPDATE persons SET updated_at = ?1 WHERE id = ?2",
            params![now, target_person_id],
        )?;
        tx.commit()?;
        Ok(())
    })
}

#[tauri::command]
pub fn get_portrait_overview(
    state: State<'_, AppState>,
    person_id: Option<i64>,
    only_star4plus: Option<bool>,
    only_raw: Option<bool>,
    only_closed_eye: Option<bool>,
    limit: Option<usize>,
) -> Result<PortraitOverviewDto, String> {
    let persons = list_persons(state.clone())?;
    let limit_i64 = limit.unwrap_or(120).clamp(1, 500) as i64;

    state.db.with_read_conn(|conn| {
        let portrait_predicate = "(
            COALESCE(an.has_face, 0) = 1
            OR COALESCE(c.photo_theme, '') = 'portrait'
            OR EXISTS (SELECT 1 FROM asset_tags t WHERE t.asset_id = a.id AND t.tag IN ('people', 'portrait', 'selfie'))
        )";

        let (total_portrait_count, raw_portrait_count, star4plus_portrait_count, closed_eye_count): (i64, i64, i64, i64) = conn.query_row(
            &format!(
                "SELECT
                    COUNT(*),
                    SUM(CASE WHEN (COALESCE(a.media_subtypes, 0) & {}) != 0 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN COALESCE(c.user_rating, c.ai_rating, 0) >= 4 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN COALESCE(an.has_closed_eye, 0) = 1 THEN 1 ELSE 0 END)
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 LEFT JOIN asset_culling c ON c.asset_id = a.id
                 WHERE a.deleted_at IS NULL AND a.media_type = 'image' AND {portrait_predicate}",
                SUBTYPE_RAW
            ),
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                ))
            },
        )?;

        let mut conds = vec![
            "a.deleted_at IS NULL".to_string(),
            "a.media_type = 'image'".to_string(),
        ];
        let mut binds: Vec<Value> = Vec::new();
        if let Some(pid) = person_id {
            let p = binds.len() + 1;
            binds.push(Value::Integer(pid));
            conds.push(format!(
                "EXISTS (SELECT 1 FROM asset_faces af WHERE af.asset_id = a.id AND af.person_id = ?{p})"
            ));
        } else {
            conds.push(portrait_predicate.to_string());
        }
        if only_star4plus.unwrap_or(false) {
            conds.push("COALESCE(c.user_rating, c.ai_rating, 0) >= 4".to_string());
        }
        if only_raw.unwrap_or(false) {
            conds.push(format!("(COALESCE(a.media_subtypes, 0) & {}) != 0", SUBTYPE_RAW));
        }
        if only_closed_eye.unwrap_or(false) {
            conds.push("COALESCE(an.has_closed_eye, 0) = 1".to_string());
        }

        let limit_idx = binds.len() + 1;
        binds.push(Value::Integer(limit_i64));
        let sql = build_culling_select_sql(
            "COALESCE(c.photo_theme, 'portrait')",
            &conds.join(" AND "),
            "ORDER BY COALESCE(c.user_rating, c.ai_rating, 0) DESC, COALESCE(a.taken_at, a.mtime) DESC, a.id DESC",
            &format!("LIMIT ?{limit_idx}"),
        );

        let mut stmt = conn.prepare(&sql)?;
        let recent_portraits = stmt
            .query_map(params_from_iter(binds.iter()), map_culling_asset_row)?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(PortraitOverviewDto {
            total_portrait_count,
            raw_portrait_count,
            star4plus_portrait_count,
            closed_eye_count,
            persons,
            recent_portraits,
        })
    })
}
