use crate::db::Database;
use crate::scanner::MediaDescriptor;
use chrono::{Datelike, Local, TimeZone, Timelike, Utc};
use rusqlite::{params, params_from_iter, types::Value, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

// media_subtypes 位掩码定义（对齐架构方案 6.1 节）
pub const SUBTYPE_LIVE_PHOTO: u32 = 1 << 0;
pub const SUBTYPE_SCREENSHOT: u32 = 1 << 1;
pub const SUBTYPE_BURST: u32 = 1 << 2;
pub const SUBTYPE_CAMERA: u32 = 1 << 6;
pub const SUBTYPE_PHONE: u32 = 1 << 7;
pub const SUBTYPE_RAW: u32 = 1 << 3;
pub const SUBTYPE_FAVORITE: u32 = 1 << 4;
pub const SUBTYPE_SCREEN_RECORDING: u32 = 1 << 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaAssetDto {
    pub id: i64,
    pub source_type: String,
    pub source_root: String,
    pub external_id: String,
    pub filename: String,
    pub format_ext: String,
    pub media_type: String,
    pub is_cloud_only: bool,
    pub file_size: i64,
    pub duration: f64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub media_subtypes: u32,
    pub scan_stage: i32,
    pub reviewed: bool,
    pub keep_count: i32,
    pub cooldown_until: Option<i64>,
    pub is_locked: bool,
    pub aesthetic_score: Option<f32>,
    pub blur_score: Option<f32>,
    pub overall_score: Option<f32>,
    pub is_utility: bool,
    pub utility_category: Option<String>,
    pub utility_reason: Option<String>,
    pub ocr_summary: Option<String>,
    pub content_tags: Vec<String>,
    pub thumb_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommend_score: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommend_reasons: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommend_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeBucketStat {
    pub total: i64,
    pub pending: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageCategoryStat {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub count: i64,
    pub size_bytes: i64,
    pub media_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatBreakdownItem {
    pub id: String,
    pub label: String,
    pub size_bytes: i64,
    pub count: i64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearCountItem {
    pub year: i32,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthCountItem {
    pub month: u32,
    pub count: i64,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearlyMonthlyItem {
    pub year: i32,
    pub total: i64,
    pub total_bytes: i64,
    pub months: Vec<MonthCountItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreBucketItem {
    pub min: i32,
    pub max: i32,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagStatItem {
    pub tag: String,
    pub count: i64,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayCountItem {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearlyHeatmapItem {
    pub year: i32,
    pub total: i64,
    pub days: Vec<DayCountItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrientationStats {
    pub landscape_count: i64,
    pub portrait_count: i64,
    pub square_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStats {
    pub phone_count: i64,
    pub camera_count: i64,
    pub raw_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInsights {
    pub span_years: i32,
    pub span_months: i32,
    pub span_range: String,
    pub peak_year: i32,
    pub peak_year_count: i64,
    pub peak_month: String,
    pub peak_month_count: i64,
    pub peak_day: String,
    pub peak_day_count: i64,
    pub avg_per_month: i64,
    pub active_months: i64,
    pub yearly_distribution: Vec<YearCountItem>,
    pub peak_year_monthly: Vec<MonthCountItem>,
    pub monthly_by_year: Vec<YearlyMonthlyItem>,
    pub score_distribution: Vec<ScoreBucketItem>,
    pub vision_scored_count: i64,
    pub total_scored_count: i64,
    pub avg_score: f32,
    pub cleaned_count: i64,
    pub video_total_duration_secs: f64,
    pub favorite_count: i64,
    pub burst_count: i64,
    pub orientation: OrientationStats,
    pub device: DeviceStats,
    pub hourly_distribution: Vec<i64>,
    pub weekday_distribution: Vec<i64>,
    pub top_tags: Vec<TagStatItem>,
    pub daily_heatmap_by_year: Vec<YearlyHeatmapItem>,
    pub largest_assets: Vec<MediaAssetDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub has_real_data: bool,
    pub total_count: i64,
    pub unreviewed_total: i64,
    pub total_bytes: i64,
    pub local_bytes: i64,
    pub cloud_bytes: i64,
    pub photos_count: i64,
    pub photos_bytes: i64,
    pub videos_count: i64,
    pub videos_bytes: i64,
    pub on_this_day_count: i64,
    pub duplicates_count: i64,
    pub duplicates_bytes: i64,
    pub similar_groups_count: i64,
    pub utility_count: i64,
    pub utility_bytes: i64,
    pub screenshots_count: i64,
    pub screenshots_bytes: i64,
    pub recordings_count: i64,
    pub recordings_bytes: i64,
    pub live_photos_count: i64,
    pub live_photos_bytes: i64,
    pub large_videos_count: i64,
    pub large_videos_bytes: i64,
    pub week_bucket: TimeBucketStat,
    pub month_bucket: TimeBucketStat,
    pub year_bucket: TimeBucketStat,
    pub usage_items: Vec<UsageCategoryStat>,
    pub format_breakdown: Vec<FormatBreakdownItem>,
    pub insights: LibraryInsights,
    pub freed_total_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMemberDto {
    pub asset: MediaAssetDto,
    pub best_score: f32,
    pub is_recommended: bool,
    pub reason_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetGroupDto {
    pub group_id: i64,
    pub group_type: String,
    pub reclaimable_bytes: i64,
    pub members: Vec<GroupMemberDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSourceDto {
    pub id: i64,
    pub source_type: String,
    pub path_or_id: String,
    pub display_name: String,
    pub source_role: String,
    pub last_scanned_at: Option<i64>,
    pub asset_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub deleted_count: usize,
    pub freed_local_bytes: i64,
    pub freed_cloud_bytes: i64,
    pub failed_ids: Vec<i64>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupLogDto {
    pub id: i64,
    pub external_id: String,
    pub filename: String,
    pub source_type: String,
    pub file_size: i64,
    pub is_cloud_only: bool,
    pub category: String,
    pub cleaned_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssetQueryFilter {
    #[serde(skip)]
    pub semantic_ids: Option<Vec<i64>>,
    pub content_tags: Option<Vec<String>>,
    pub category: Option<String>,
    pub source_root: Option<String>,
    pub media_type: Option<String>,
    pub only_unreviewed: Option<bool>,
    pub search: Option<String>,
    pub sort_by: Option<String>, // 'date_desc' | 'size_desc' | 'score_desc' | 'random'
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub large_video_threshold_mb: Option<i64>,
    pub score_min: Option<f32>,
    pub score_max: Option<f32>,
    pub taken_start: Option<i64>,
    pub taken_end: Option<i64>,
    pub taken_hour: Option<u32>,
    pub taken_weekday: Option<u32>, // 0 = 周一 .. 6 = 周日
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetPageDto {
    pub items: Vec<MediaAssetDto>,
    pub total_count: i64,
}

#[derive(Debug, Clone)]
pub struct AssetScanRow {
    pub id: i64,
    pub source_type: String,
    pub source_root: String,
    pub external_id: String,
    pub filename: String,
    pub format_ext: String,
    pub media_type: String,
    pub is_cloud_only: bool,
    pub file_size: i64,
    pub duration: f64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub media_subtypes: u32,
    pub content_id: Option<String>,
    pub phash: Option<i64>,
    pub scan_stage: i32,
    pub aesthetic_score: Option<f32>,
    pub blur_score: Option<f32>,
    pub exposure_score: Option<f32>,
    pub has_face: bool,
    pub face_quality: Option<f32>,
    pub has_closed_eye: bool,
    pub has_smile: bool,
    pub is_utility: bool,
    pub overall_score: Option<f32>,
}

impl Database {
    pub fn upsert_scan_source(
        &self,
        source_type: &str,
        path_or_id: &str,
        display_name: &str,
    ) -> Result<i64, String> {
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO scan_sources (source_type, path_or_id, display_name, last_scanned_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path_or_id) DO UPDATE SET
                   display_name = excluded.display_name,
                   last_scanned_at = excluded.last_scanned_at",
                params![source_type, path_or_id, display_name, now],
            )?;
            let id: i64 = conn.query_row(
                "SELECT id FROM scan_sources WHERE path_or_id = ?1",
                params![path_or_id],
                |row| row.get(0),
            )?;
            Ok(id)
        })
    }

    pub fn update_scan_source_count(&self, path_or_id: &str, count: i64) -> Result<(), String> {
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE scan_sources SET asset_count = ?1, last_scanned_at = ?2 WHERE path_or_id = ?3",
                params![count, now, path_or_id],
            )?;
            Ok(())
        })
    }

    pub fn list_scan_sources(&self) -> Result<Vec<ScanSourceDto>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.source_type, s.path_or_id, s.display_name, COALESCE(s.source_role, 'daily'),
                        s.last_scanned_at,
                        (SELECT COUNT(*) FROM assets a WHERE a.source_root = s.path_or_id AND a.deleted_at IS NULL) AS active_cnt,
                        s.asset_count
                 FROM scan_sources s
                 ORDER BY s.last_scanned_at DESC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    let active_cnt: i64 = row.get(6)?;
                    let stored_cnt: i64 = row.get(7)?;
                    Ok(ScanSourceDto {
                        id: row.get(0)?,
                        source_type: row.get(1)?,
                        path_or_id: row.get(2)?,
                        display_name: row.get(3)?,
                        source_role: row.get(4)?,
                        last_scanned_at: row.get(5)?,
                        asset_count: if active_cnt > 0 { active_cnt } else { stored_cnt },
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn set_scan_source_role(&self, source_id: i64, role: &str) -> Result<(), String> {
        let normalized = if role == "studio" { "studio" } else { "daily" };
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE scan_sources SET source_role = ?1 WHERE id = ?2",
                params![normalized, source_id],
            )?;
            Ok(())
        })
    }

    pub fn remove_scan_source(&self, source_id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            let info: Option<(String, String)> = conn
                .query_row(
                    "SELECT source_type, path_or_id FROM scan_sources WHERE id = ?1",
                    params![source_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            if let Some((source_type, path_or_id)) = info {
                let tx = conn.transaction()?;
                if source_type == "photokit" {
                    tx.execute(
                        "DELETE FROM assets WHERE source_root = ?1 OR source_type = 'photokit'",
                        params![path_or_id],
                    )?;
                } else {
                    tx.execute(
                        "DELETE FROM assets WHERE source_root = ?1",
                        params![path_or_id],
                    )?;
                }
                tx.execute("DELETE FROM scan_sources WHERE id = ?1", params![source_id])?;
                tx.commit()?;
            }
            Ok(())
        })
    }

    pub fn reset_library_index(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "DELETE FROM app_settings WHERE key='siglip_snapshot';
                 DELETE FROM assets_ocr_fts;
                 DELETE FROM ink_outputs;
                 DELETE FROM asset_culling;
                 DELETE FROM asset_faces;
                 DELETE FROM persons;
                 DELETE FROM asset_groups;
                 DELETE FROM asset_analysis;
                 DELETE FROM assets;
                 DELETE FROM scan_sources;",
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    /// Stage 0 增量枚举快照：一次索引查询读出当前数据源已入库资产的关键元数据。
    pub fn load_source_asset_snapshots(
        &self,
        source_root: &str,
    ) -> Result<std::collections::HashMap<String, crate::scanner::CachedAssetSnapshot>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT external_id, filename, COALESCE(format_ext, ''), is_cloud_only,
                        file_size, duration, mtime, COALESCE(taken_at, mtime),
                        width, height, COALESCE(media_subtypes, 0)
                 FROM assets
                 WHERE source_root = ?1 AND deleted_at IS NULL",
            )?;
            let mut map = std::collections::HashMap::new();
            let rows = stmt.query_map(params![source_root], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    crate::scanner::CachedAssetSnapshot {
                        filename: r.get(1)?,
                        format_ext: r.get(2)?,
                        is_cloud_only: r.get::<_, i32>(3)? != 0,
                        file_size: r.get(4)?,
                        duration: r.get(5)?,
                        mtime: r.get(6)?,
                        taken_at: r.get(7)?,
                        width: r.get(8)?,
                        height: r.get(9)?,
                        media_subtypes: r.get::<_, i64>(10)? as u32,
                    },
                ))
            })?;
            for row in rows {
                let (ext_id, snap) = row?;
                map.insert(ext_id, snap);
            }
            Ok(map)
        })
    }

    /// Stage 0 批量增量入库：相同 (external_id, file_size, mtime) 跳过，同时确保 source_root 与 rel_dir 补齐。
    pub fn upsert_assets_batch(&self, items: &[MediaDescriptor]) -> Result<(usize, usize), String> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut inserted_or_updated = 0usize;
            let mut skipped = 0usize;

            {
                let mut select_stmt = tx.prepare_cached(
                    "SELECT file_size, mtime, deleted_at, source_root, width, height, taken_at, media_subtypes, is_cloud_only, COALESCE(rel_dir, '')
                     FROM assets WHERE external_id = ?1",
                )?;
                let mut fix_root_stmt = tx.prepare_cached(
                    "UPDATE assets
                     SET source_root = ?2,
                         width = CASE WHEN width = 0 THEN ?3 ELSE width END,
                         height = CASE WHEN height = 0 THEN ?4 ELSE height END,
                         duration = CASE WHEN duration = 0 THEN ?5 ELSE duration END,
                         taken_at = CASE WHEN ?6 > 0 THEN ?6 ELSE taken_at END,
                         media_subtypes = ?7, is_cloud_only = ?8,
                         rel_dir = ?9
                     WHERE external_id = ?1",
                )?;
                let mut insert_stmt = tx.prepare_cached(
                    "INSERT INTO assets (
                        source_type, source_root, rel_dir, external_id, filename, format_ext, media_type,
                        is_cloud_only, file_size, duration, mtime, taken_at,
                        width, height, media_subtypes, content_id, scan_stage
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0)
                    ON CONFLICT(external_id) DO UPDATE SET
                        source_root = excluded.source_root,
                        rel_dir = excluded.rel_dir,
                        filename = excluded.filename,
                        format_ext = excluded.format_ext,
                        is_cloud_only = excluded.is_cloud_only,
                        file_size = excluded.file_size,
                        duration = excluded.duration,
                        mtime = excluded.mtime,
                        taken_at = excluded.taken_at,
                        width = CASE WHEN excluded.width > 0 THEN excluded.width ELSE assets.width END,
                        height = CASE WHEN excluded.height > 0 THEN excluded.height ELSE assets.height END,
                        media_subtypes = excluded.media_subtypes,
                        content_id = excluded.content_id,
                        phash = NULL,
                        scan_stage = 0,
                        deleted_at = NULL",
                )?;

                type Existing = (i64, i64, Option<i64>, String, i32, i32, Option<i64>, u32, bool, String);
                for item in items {
                    let rel_dir = if item.source_type == "local" {
                        crate::db::compute_rel_dir(&item.source_root, &item.external_id)
                    } else {
                        String::new()
                    };
                    let existing: Option<Existing> =
                        select_stmt
                            .query_row(params![item.external_id], |r| {
                                Ok((
                                    r.get(0)?,
                                    r.get(1)?,
                                    r.get(2)?,
                                    r.get(3)?,
                                    r.get(4)?,
                                    r.get(5)?,
                                    r.get(6)?,
                                    r.get(7)?,
                                    r.get(8)?,
                                    r.get(9)?,
                                ))
                            })
                            .optional()?;

                    if let Some((old_size, old_mtime, deleted_at, old_root, old_w, old_h, old_taken, old_types, old_cloud, old_rel_dir)) =
                        existing
                    {
                        if old_size == item.file_size
                            && old_mtime == item.mtime
                            && deleted_at.is_none()
                        {
                            if old_root != item.source_root
                                || old_rel_dir != rel_dir
                                || old_cloud != item.is_cloud_only
                                || old_types != item.media_subtypes
                                || (old_w == 0 && item.width > 0)
                                || (old_h == 0 && item.height > 0)
                                || old_taken.unwrap_or(0) == 0
                            {
                                fix_root_stmt.execute(params![
                                    item.external_id,
                                    item.source_root,
                                    item.width,
                                    item.height,
                                    item.duration,
                                    item.taken_at,
                                    item.media_subtypes as i64,
                                    item.is_cloud_only,
                                    rel_dir,
                                ])?;
                            }
                            skipped += 1;
                            continue;
                        }
                    }

                    insert_stmt.execute(params![
                        item.source_type,
                        item.source_root,
                        rel_dir,
                        item.external_id,
                        item.filename,
                        item.format_ext,
                        item.media_type,
                        i32::from(item.is_cloud_only),
                        item.file_size,
                        item.duration,
                        item.mtime,
                        item.taken_at,
                        item.width,
                        item.height,
                        item.media_subtypes as i64,
                        item.content_id,
                    ])?;
                    inserted_or_updated += 1;
                }
            }

            tx.commit()?;
            Ok((inserted_or_updated, skipped))
        })
    }

    /// 增量重扫时，移除磁盘上或系统相册中已不存在的脏索引记录。
    pub fn prune_missing_assets_for_source(
        &self,
        source_root: &str,
        seen_external_ids: &HashSet<String>,
    ) -> Result<usize, String> {
        self.with_conn(|conn| {
            let existing: Vec<(i64, String)> = {
                let mut stmt = conn.prepare(
                    "SELECT id, external_id FROM assets WHERE source_root = ?1 AND deleted_at IS NULL",
                )?;
                let rows = stmt
                    .query_map(params![source_root], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<Vec<_>, _>>()?;
                rows
            };

            let to_prune: Vec<i64> = existing
                .into_iter()
                .filter(|(_, ext_id)| !seen_external_ids.contains(ext_id))
                .map(|(id, _)| id)
                .collect();

            if to_prune.is_empty() {
                return Ok(0);
            }

            let tx = conn.transaction()?;
            {
                let mut del = tx.prepare_cached("DELETE FROM assets WHERE id = ?1")?;
                for id in &to_prune {
                    del.execute(params![id])?;
                }
            }
            tx.commit()?;
            Ok(to_prune.len())
        })
    }

    pub fn load_active_assets_for_pipeline(&self) -> Result<Vec<AssetScanRow>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id,
                        a.filename, a.media_type, a.is_cloud_only,
                        a.file_size, a.duration, COALESCE(a.taken_at, a.mtime),
                        a.width, a.height, a.media_subtypes, a.content_id,
                        a.phash, a.scan_stage,
                        an.aesthetic_score, an.blur_score, an.exposure_score,
                        COALESCE(an.has_face, 0), an.face_quality,
                        COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
                        COALESCE(an.is_utility, 0), an.overall_score,
                        COALESCE(a.format_ext, '')
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL
                 ORDER BY a.id ASC",
            )?;
            let rows = stmt
                .query_map([], map_scan_row)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// 优先加载已成组候选、再按拍摄时间倒序加载尚未做 Apple Vision 美学评分的活跃图片。
    pub fn load_images_for_vision_scoring(&self, limit: usize) -> Result<Vec<AssetScanRow>, String> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id,
                        a.filename, a.media_type, a.is_cloud_only,
                        a.file_size, a.duration, COALESCE(a.taken_at, a.mtime),
                        a.width, a.height, a.media_subtypes, a.content_id,
                        a.phash, a.scan_stage,
                        an.aesthetic_score, an.blur_score, an.exposure_score,
                        COALESCE(an.has_face, 0), an.face_quality,
                        COALESCE(an.has_closed_eye, 0), COALESCE(an.has_smile, 0),
                        COALESCE(an.is_utility, 0), an.overall_score,
                        COALESCE(a.format_ext, '')
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL
                   AND a.media_type = 'image'
                   AND an.aesthetic_score IS NULL
                 ORDER BY EXISTS (SELECT 1 FROM asset_groups g WHERE g.asset_id = a.id) DESC,
                          COALESCE(a.taken_at, a.mtime) DESC,
                          a.id DESC",
            );
            if limit > 0 {
                sql.push_str(&format!(" LIMIT {}", limit));
            }
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], map_scan_row)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn update_asset_hashes(
        &self,
        asset_id: i64,
        partial_hash: Option<&[u8]>,
        blake3_hash: Option<&[u8]>,
        stage: i32,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE assets SET partial_hash = COALESCE(?2, partial_hash),
                                   blake3_hash = COALESCE(?3, blake3_hash),
                                   scan_stage = MAX(scan_stage, ?4)
                 WHERE id = ?1",
                params![asset_id, partial_hash, blake3_hash, stage],
            )?;
            Ok(())
        })
    }

    pub fn update_asset_phash_and_dims(
        &self,
        asset_id: i64,
        phash: i64,
        width: i32,
        height: i32,
        blur_score: f32,
        exposure_score: f32,
        overall_score: f32,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE assets SET phash = ?2,
                                   width = CASE WHEN width = 0 THEN ?3 ELSE width END,
                                   height = CASE WHEN height = 0 THEN ?4 ELSE height END,
                                   scan_stage = MAX(scan_stage, 2)
                 WHERE id = ?1",
                params![asset_id, phash, width, height],
            )?;
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, blur_score, exposure_score, overall_score)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   blur_score = excluded.blur_score,
                   exposure_score = excluded.exposure_score,
                   overall_score = CASE
                     WHEN asset_analysis.aesthetic_score IS NULL THEN excluded.overall_score
                     ELSE asset_analysis.overall_score
                   END",
                params![asset_id, blur_score, exposure_score, overall_score],
            )?;
            Ok(())
        })
    }

    pub fn update_asset_aesthetics_and_score(
        &self,
        asset_id: i64,
        aesthetic_score: f32,
        is_vision_utility: bool,
        blur_score: Option<f32>,
        exposure_score: Option<f32>,
        overall_score: f32,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, aesthetic_score, is_utility, blur_score, exposure_score, overall_score)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   aesthetic_score = excluded.aesthetic_score,
                   is_utility = CASE WHEN excluded.is_utility = 1 THEN 1 ELSE asset_analysis.is_utility END,
                   blur_score = COALESCE(excluded.blur_score, asset_analysis.blur_score),
                   exposure_score = COALESCE(excluded.exposure_score, asset_analysis.exposure_score),
                   overall_score = excluded.overall_score",
                params![
                    asset_id,
                    aesthetic_score,
                    i32::from(is_vision_utility),
                    blur_score,
                    exposure_score,
                    overall_score
                ],
            )?;
            conn.execute(
                "UPDATE assets SET scan_stage = MAX(scan_stage, 3) WHERE id = ?1",
                params![asset_id],
            )?;
            Ok(())
        })
    }

    pub fn upsert_asset_utility(
        &self,
        asset_id: i64,
        is_utility: bool,
        utility_category: Option<&str>,
        utility_reason: Option<&str>,
        aesthetic_score: Option<f32>,
        has_barcode: bool,
        top_labels_json: Option<&str>,
        ocr_text_raw: Option<&str>,
        feature_vec: Option<&[f32]>,
        advance_stage3: bool,
    ) -> Result<(), String> {
        let vec_blob: Option<Vec<u8>> = feature_vec.map(|v| {
            let mut buf = Vec::with_capacity(v.len() * 4);
            for &f in v {
                buf.extend_from_slice(&f.to_le_bytes());
            }
            buf
        });
        let ocr_full: Option<String> = ocr_text_raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(4000).collect());
        let ocr_short: Option<String> = ocr_full
            .as_deref()
            .map(|s| s.chars().take(240).collect());
        let ocr_status_val: Option<i32> = ocr_full.as_ref().map(|_| 1);

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis (
                    asset_id, aesthetic_score, is_utility, has_barcode,
                    top_labels, ocr_summary, ocr_text, ocr_status, utility_category, utility_reason, feature_vec
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, COALESCE(?8, 0), ?9, ?10, ?11)
                 ON CONFLICT(asset_id) DO UPDATE SET
                    aesthetic_score = COALESCE(excluded.aesthetic_score, asset_analysis.aesthetic_score),
                    is_utility = excluded.is_utility,
                    has_barcode = CASE WHEN excluded.has_barcode = 1 THEN 1 ELSE asset_analysis.has_barcode END,
                    top_labels = COALESCE(excluded.top_labels, asset_analysis.top_labels),
                    ocr_summary = COALESCE(excluded.ocr_summary, asset_analysis.ocr_summary),
                    ocr_text = COALESCE(excluded.ocr_text, asset_analysis.ocr_text),
                    ocr_status = CASE WHEN excluded.ocr_status > 0 THEN excluded.ocr_status ELSE asset_analysis.ocr_status END,
                    utility_category = excluded.utility_category,
                    utility_reason = excluded.utility_reason,
                    feature_vec = COALESCE(excluded.feature_vec, asset_analysis.feature_vec)",
                params![
                    asset_id,
                    aesthetic_score,
                    i32::from(is_utility),
                    i32::from(has_barcode),
                    top_labels_json,
                    ocr_short,
                    ocr_full,
                    ocr_status_val,
                    utility_category,
                    utility_reason,
                    vec_blob
                ],
            )?;
            if advance_stage3 {
                conn.execute(
                    "UPDATE assets SET scan_stage = MAX(scan_stage, 3) WHERE id = ?1",
                    params![asset_id],
                )?;
            }
            Ok(())
        })
    }

    pub fn upsert_asset_utility_rules_batch(
        &self,
        items: &[(i64, bool, &str, &str)],
    ) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO asset_analysis (
                        asset_id, is_utility, has_barcode, utility_category, utility_reason
                     )
                     SELECT id, ?2, 0, ?3, ?4 FROM assets WHERE id = ?1 AND deleted_at IS NULL
                     ON CONFLICT(asset_id) DO UPDATE SET
                        is_utility = excluded.is_utility,
                        utility_category = excluded.utility_category,
                        utility_reason = excluded.utility_reason",
                )?;
                for &(asset_id, is_utility, category, reason) in items {
                    stmt.execute(params![asset_id, i32::from(is_utility), category, reason])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn update_asset_face_analysis(
        &self,
        asset_id: i64,
        has_face: bool,
        face_quality: f32,
        has_closed_eye: bool,
        has_smile: bool,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, has_face, face_quality, has_closed_eye, has_smile)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   has_face = excluded.has_face,
                   face_quality = excluded.face_quality,
                   has_closed_eye = excluded.has_closed_eye,
                   has_smile = excluded.has_smile",
                params![
                    asset_id,
                    i32::from(has_face),
                    face_quality,
                    i32::from(has_closed_eye),
                    i32::from(has_smile)
                ],
            )?;
            Ok(())
        })
    }

    pub fn load_feature_vectors(&self) -> Result<Vec<(i64, Vec<f32>)>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT an.asset_id, an.feature_vec
                 FROM asset_analysis an
                 JOIN assets a ON a.id = an.asset_id
                 WHERE a.deleted_at IS NULL AND an.feature_vec IS NOT NULL",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    let id: i64 = row.get(0)?;
                    let blob: Vec<u8> = row.get(1)?;
                    let mut vec = Vec::with_capacity(blob.len() / 4);
                    for chunk in blob.chunks_exact(4) {
                        vec.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                    }
                    Ok((id, vec))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn replace_asset_groups(
        &self,
        groups: &[(i64, String, Vec<(i64, f32, bool, Vec<String>)>)],
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM asset_groups", [])?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO asset_groups (group_id, asset_id, group_type, best_score, is_recommended, reason_tags)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?;
                for (group_id, group_type, members) in groups {
                    for (asset_id, score, is_rec, tags) in members {
                        let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".into());
                        stmt.execute(params![
                            group_id,
                            asset_id,
                            group_type,
                            score,
                            i32::from(*is_rec),
                            tags_json
                        ])?;
                    }
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_asset_source_info(
        &self,
        asset_id: i64,
    ) -> Result<Option<(String, String, String, bool, u32)>, String> {
        self.with_read_conn(|conn| {
            conn.query_row(
                "SELECT source_type, external_id, media_type, is_cloud_only, MAX(width, height)
                 FROM assets WHERE id = ?1 AND deleted_at IS NULL",
                params![asset_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i32>(3)? != 0,
                        r.get::<_, i64>(4)?.max(0) as u32,
                    ))
                },
            )
            .optional()
        })
    }

    pub fn mark_assets_reviewed(&self, asset_ids: &[i64], reviewed: bool) -> Result<usize, String> {
        if asset_ids.is_empty() {
            return Ok(0);
        }
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut changed = 0usize;
            {
                if reviewed {
                    let mut sel = tx.prepare_cached("SELECT COALESCE(keep_count, 0) FROM assets WHERE id = ?1")?;
                    let mut upd = tx.prepare_cached(
                        "UPDATE assets
                         SET reviewed = 1,
                             keep_count = ?2,
                             last_reviewed_at = ?3,
                             cooldown_until = ?4
                         WHERE id = ?1",
                    )?;
                    for &id in asset_ids {
                        let prev_keep: i32 = sel.query_row(params![id], |r| r.get(0)).unwrap_or(0);
                        let next_keep = prev_keep.saturating_add(1);
                        let days = crate::engine::preference::cooldown_days_for_keep_count(next_keep);
                        let cooldown_until = now + days * 86400;
                        changed += upd.execute(params![id, next_keep, now, cooldown_until])?;
                    }
                } else {
                    let mut stmt = tx.prepare_cached(
                        "UPDATE assets SET reviewed = 0, cooldown_until = NULL WHERE id = ?1",
                    )?;
                    for &id in asset_ids {
                        changed += stmt.execute(params![id])?;
                    }
                }
            }
            tx.commit()?;
            Ok(changed)
        })
    }

    pub fn set_asset_locked(&self, asset_id: i64, locked: bool) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE assets SET is_locked = ?2 WHERE id = ?1",
                params![asset_id, i32::from(locked)],
            )?;
            Ok(())
        })
    }

    pub fn mark_live_photo_slimmed(
        &self,
        asset_id: i64,
        mov_path: &str,
        mov_size: i64,
    ) -> Result<(), String> {
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE assets SET media_subtypes = (media_subtypes & ~1) WHERE id = ?1",
                params![asset_id],
            )?;
            let mov_filename = std::path::Path::new(mov_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty());
            tx.execute(
                "INSERT INTO cleanup_logs (asset_id, external_id, filename, source_type, file_size, is_cloud_only, category, cleaned_at)
                 VALUES (?1, ?2, ?3, 'local', ?4, 0, 'livephotos_slim', ?5)",
                params![asset_id, mov_path, mov_filename, mov_size, now],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_cleanup_logs(&self, limit: usize) -> Result<Vec<CleanupLogDto>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT l.id,
                        l.external_id,
                        COALESCE(NULLIF(TRIM(l.filename), ''), NULLIF(TRIM(a.filename), '')),
                        l.source_type,
                        l.file_size,
                        l.is_cloud_only,
                        COALESCE(l.category, 'cleanup'),
                        l.cleaned_at
                 FROM cleanup_logs l
                 LEFT JOIN assets a ON a.id = l.asset_id
                 ORDER BY l.cleaned_at DESC, l.id DESC
                 LIMIT ?1",
            )?;
            let rows = stmt
                .query_map(params![limit.min(200) as i64], |r| {
                    let external_id: String = r.get(1)?;
                    let stored_filename: Option<String> = r.get(2)?;
                    let source_type: String = r.get(3)?;
                    let filename = stored_filename.unwrap_or_else(|| {
                        if source_type == "photokit" {
                            "系统相册照片".to_string()
                        } else {
                            std::path::Path::new(&external_id)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| external_id.clone())
                        }
                    });
                    Ok(CleanupLogDto {
                        id: r.get(0)?,
                        external_id,
                        filename,
                        source_type,
                        file_size: r.get(4)?,
                        is_cloud_only: r.get::<_, i32>(5)? != 0,
                        category: r.get(6)?,
                        cleaned_at: r.get(7)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn get_library_overview(&self, large_video_threshold_mb: i64) -> Result<LibraryOverview, String> {
        let large_threshold_bytes = large_video_threshold_mb.max(50) * 1024 * 1024;
        let now = Local::now();
        let now_ts = now.timestamp();
        let week_ago = now_ts - 7 * 86400;
        let month_ago = now_ts - 30 * 86400;
        let year_ago = now_ts - 365 * 86400;
        let today_month = now.month();
        let today_day = now.day();
        let current_year = now.year();

        self.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.media_type, a.is_cloud_only, a.file_size,
                        COALESCE(a.taken_at, a.mtime), a.media_subtypes, a.format_ext, a.reviewed,
                        COALESCE(an.is_utility, 0), an.aesthetic_score, an.overall_score,
                        a.width, a.height, a.duration
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL",
            )?;

            let mut total_count = 0i64;
            let mut unreviewed_total = 0i64;
            let mut total_bytes = 0i64;
            let mut local_bytes = 0i64;
            let mut cloud_bytes = 0i64;
            let mut photos_count = 0i64;
            let mut photos_bytes = 0i64;
            let mut videos_count = 0i64;
            let mut videos_bytes = 0i64;
            let mut on_this_day_count = 0i64;
            let mut utility_count = 0i64;
            let mut utility_bytes = 0i64;

            let mut screenshots_count = 0i64;
            let mut screenshots_bytes = 0i64;
            let mut recordings_count = 0i64;
            let mut recordings_bytes = 0i64;
            let mut live_photos_count = 0i64;
            let mut live_photos_bytes = 0i64;
            let mut large_videos_count = 0i64;
            let mut large_videos_bytes = 0i64;

            let mut week_total = 0i64;
            let mut week_pending = 0i64;
            let mut month_total = 0i64;
            let mut month_pending = 0i64;
            let mut year_total = 0i64;
            let mut year_pending = 0i64;

            let mut video_fmt_bytes = 0i64;
            let mut video_fmt_count = 0i64;
            let mut heic_fmt_bytes = 0i64;
            let mut heic_fmt_count = 0i64;
            let mut png_fmt_bytes = 0i64;
            let mut png_fmt_count = 0i64;
            let mut other_fmt_bytes = 0i64;
            let mut other_fmt_count = 0i64;

            let mut min_ts: Option<i64> = None;
            let mut max_ts: Option<i64> = None;
            let mut year_counts: BTreeMap<i32, i64> = BTreeMap::new();
            let mut year_bytes: BTreeMap<i32, i64> = BTreeMap::new();
            let mut year_month_counts: BTreeMap<(i32, u32), i64> = BTreeMap::new();
            let mut year_month_bytes: BTreeMap<(i32, u32), i64> = BTreeMap::new();
            let mut year_day_counts: BTreeMap<i32, BTreeMap<(u32, u32), i64>> = BTreeMap::new();
            let mut hourly_bins = [0i64; 24];
            let mut weekday_bins = [0i64; 7];
            let mut score_bins = [0i64; 10];
            let mut vision_scored_count = 0i64;
            let mut total_scored_count = 0i64;
            let mut score_sum = 0.0f64;
            let mut video_total_duration_secs = 0.0f64;
            let mut favorite_count = 0i64;
            let mut burst_count = 0i64;
            let mut orientation = OrientationStats::default();
            let mut device = DeviceStats::default();

            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(1)?,
                    row.get::<_, i32>(2)? != 0,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)? as u32,
                    row.get::<_, String>(6)?,
                    row.get::<_, i32>(7)? != 0,
                    row.get::<_, i32>(8)? != 0,
                    row.get::<_, Option<f32>>(9)?,
                    row.get::<_, Option<f32>>(10)?,
                    row.get::<_, i32>(11)?,
                    row.get::<_, i32>(12)?,
                    row.get::<_, f64>(13)?,
                ))
            })?;

            for row_res in rows {
                let (
                    media_type,
                    is_cloud,
                    file_size,
                    taken_at,
                    subtypes,
                    format_ext,
                    reviewed,
                    is_util,
                    aesthetic_score,
                    overall_score,
                    width,
                    height,
                    duration,
                ) = row_res?;

                total_count += 1;
                if !reviewed {
                    unreviewed_total += 1;
                }
                total_bytes += file_size;
                if is_cloud {
                    cloud_bytes += file_size;
                } else {
                    local_bytes += file_size;
                }

                if width > 0 && height > 0 {
                    let w = width as i64;
                    let h = height as i64;
                    if w * 100 > h * 105 {
                        orientation.landscape_count += 1;
                    } else if h * 100 > w * 105 {
                        orientation.portrait_count += 1;
                    } else {
                        orientation.square_count += 1;
                    }
                }

                if media_type == "video" {
                    videos_count += 1;
                    videos_bytes += file_size;
                    video_fmt_bytes += file_size;
                    video_fmt_count += 1;
                    if duration > 0.0 && duration.is_finite() {
                        video_total_duration_secs += duration;
                    }
                    if file_size >= large_threshold_bytes {
                        large_videos_count += 1;
                        large_videos_bytes += file_size;
                    }
                } else {
                    photos_count += 1;
                    photos_bytes += file_size;
                    if aesthetic_score.is_some() {
                        vision_scored_count += 1;
                    }
                    if let Some(score) = overall_score {
                        total_scored_count += 1;
                        score_sum += score as f64;
                        let bin = if score >= 90.0 {
                            9
                        } else {
                            (score.max(0.0) / 10.0).floor() as usize
                        }
                        .min(9);
                        score_bins[bin] += 1;
                    }
                    match format_ext.as_str() {
                        "heic" | "heif" => {
                            heic_fmt_bytes += file_size;
                            heic_fmt_count += 1;
                        }
                        "png" => {
                            png_fmt_bytes += file_size;
                            png_fmt_count += 1;
                        }
                        _ => {
                            other_fmt_bytes += file_size;
                            other_fmt_count += 1;
                        }
                    }
                }

                if subtypes & SUBTYPE_SCREENSHOT != 0 {
                    screenshots_count += 1;
                    screenshots_bytes += file_size;
                }
                if subtypes & SUBTYPE_SCREEN_RECORDING != 0 {
                    recordings_count += 1;
                    recordings_bytes += file_size;
                }
                if subtypes & SUBTYPE_LIVE_PHOTO != 0 {
                    live_photos_count += 1;
                    live_photos_bytes += file_size;
                }
                if subtypes & SUBTYPE_FAVORITE != 0 {
                    favorite_count += 1;
                }
                if subtypes & SUBTYPE_BURST != 0 {
                    burst_count += 1;
                }
                if subtypes & SUBTYPE_PHONE != 0 {
                    device.phone_count += 1;
                }
                if subtypes & SUBTYPE_CAMERA != 0 {
                    device.camera_count += 1;
                }
                if subtypes & SUBTYPE_RAW != 0 {
                    device.raw_count += 1;
                }
                if is_util {
                    utility_count += 1;
                    utility_bytes += file_size;
                }

                if taken_at >= week_ago {
                    week_total += 1;
                    if !reviewed {
                        week_pending += 1;
                    }
                }
                if taken_at >= month_ago {
                    month_total += 1;
                    if !reviewed {
                        month_pending += 1;
                    }
                }
                if taken_at >= year_ago {
                    year_total += 1;
                    if !reviewed {
                        year_pending += 1;
                    }
                }

                if taken_at > 0 {
                    min_ts = Some(min_ts.map_or(taken_at, |v| v.min(taken_at)));
                    max_ts = Some(max_ts.map_or(taken_at, |v| v.max(taken_at)));
                    if let Some(dt) = Local.timestamp_opt(taken_at, 0).single() {
                        let y = dt.year();
                        let m = dt.month();
                        let d = dt.day();
                        *year_counts.entry(y).or_insert(0) += 1;
                        *year_bytes.entry(y).or_insert(0) += file_size;
                        *year_month_counts.entry((y, m)).or_insert(0) += 1;
                        *year_month_bytes.entry((y, m)).or_insert(0) += file_size;
                        *year_day_counts
                            .entry(y)
                            .or_default()
                            .entry((m, d))
                            .or_insert(0) += 1;
                        let hour_idx = (dt.hour() as usize).min(23);
                        hourly_bins[hour_idx] += 1;
                        let wd_idx = (dt.weekday().num_days_from_monday() as usize).min(6);
                        weekday_bins[wd_idx] += 1;
                        if y < current_year && m == today_month && d == today_day {
                            on_this_day_count += 1;
                        }
                    }
                }
            }

            let (duplicates_count, duplicates_bytes): (i64, i64) = conn.query_row(
                "SELECT COUNT(*), COALESCE(SUM(a.file_size), 0)
                 FROM asset_groups g
                 JOIN assets a ON a.id = g.asset_id
                 WHERE a.deleted_at IS NULL
                   AND g.group_type IN ('exact', 'cloud_dup')
                   AND g.is_recommended = 0",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;

            let similar_groups_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM (
                    SELECT g.group_id FROM asset_groups g
                    JOIN assets a ON a.id = g.asset_id
                    WHERE a.deleted_at IS NULL
                    GROUP BY g.group_id HAVING COUNT(*) >= 2
                 )",
                [],
                |r| r.get(0),
            )?;

            let (cleaned_count, freed_total_bytes): (i64, i64) = conn.query_row(
                "SELECT COUNT(*), COALESCE(SUM(file_size), 0) FROM cleanup_logs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;

            let mut tag_stmt = conn.prepare(
                "SELECT t.tag, COUNT(*) AS cnt, COALESCE(SUM(a.file_size), 0) AS total_bytes
                 FROM asset_tags t
                 JOIN assets a ON a.id = t.asset_id
                 WHERE a.deleted_at IS NULL
                   AND t.tag NOT IN ('phone', 'camera', 'raw')
                 GROUP BY t.tag
                 ORDER BY cnt DESC, total_bytes DESC
                 LIMIT 8",
            )?;
            let top_tags: Vec<TagStatItem> = tag_stmt
                .query_map([], |r| {
                    Ok(TagStatItem {
                        tag: r.get(0)?,
                        count: r.get(1)?,
                        size_bytes: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;

            let mut largest_stmt = conn.prepare(
                "SELECT a.id, a.source_type, a.source_root, a.external_id, a.filename, a.format_ext,
                        a.media_type, a.is_cloud_only, a.file_size, a.duration, COALESCE(a.taken_at, a.mtime),
                        a.width, a.height, a.media_subtypes, a.scan_stage, a.reviewed,
                        an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                        an.utility_category, an.utility_reason, an.ocr_summary, an.overall_score,
                        (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id=a.id) AS content_tags
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL
                 ORDER BY a.file_size DESC
                 LIMIT 5",
            )?;
            let largest_assets: Vec<MediaAssetDto> = largest_stmt
                .query_map([], map_asset_row)?
                .collect::<Result<Vec<_>, _>>()?;

            let usage_items = vec![
                UsageCategoryStat {
                    id: "screenshots".into(),
                    title: "截图".into(),
                    desc: "系统截图".into(),
                    count: screenshots_count,
                    size_bytes: screenshots_bytes,
                    media_type: "image".into(),
                },
                UsageCategoryStat {
                    id: "livephotos".into(),
                    title: "Live Photos".into(),
                    desc: "包含动态片段".into(),
                    count: live_photos_count,
                    size_bytes: live_photos_bytes,
                    media_type: "image".into(),
                },
                UsageCategoryStat {
                    id: "largevideos".into(),
                    title: "大视频".into(),
                    desc: format!("单项超过 {} MB", large_video_threshold_mb),
                    count: large_videos_count,
                    size_bytes: large_videos_bytes,
                    media_type: "video".into(),
                },
            ];

            let denom = (total_bytes.max(1)) as f64;
            let format_breakdown = vec![
                FormatBreakdownItem {
                    id: "video".into(),
                    label: "MOV / MP4 视频".into(),
                    size_bytes: video_fmt_bytes,
                    count: video_fmt_count,
                    percent: if total_count > 0 {
                        (video_fmt_bytes as f64 / denom) * 100.0
                    } else {
                        0.0
                    },
                },
                FormatBreakdownItem {
                    id: "heic".into(),
                    label: "HEIC / HEIF 高效照片".into(),
                    size_bytes: heic_fmt_bytes,
                    count: heic_fmt_count,
                    percent: if total_count > 0 {
                        (heic_fmt_bytes as f64 / denom) * 100.0
                    } else {
                        0.0
                    },
                },
                FormatBreakdownItem {
                    id: "png".into(),
                    label: "PNG 截图与无损图片".into(),
                    size_bytes: png_fmt_bytes,
                    count: png_fmt_count,
                    percent: if total_count > 0 {
                        (png_fmt_bytes as f64 / denom) * 100.0
                    } else {
                        0.0
                    },
                },
                FormatBreakdownItem {
                    id: "other".into(),
                    label: "JPG / RAW 与其他照片".into(),
                    size_bytes: other_fmt_bytes,
                    count: other_fmt_count,
                    percent: if total_count > 0 {
                        (other_fmt_bytes as f64 / denom) * 100.0
                    } else {
                        0.0
                    },
                },
            ];

            let (span_years, span_months, span_range) = match (min_ts, max_ts) {
                (Some(min_t), Some(max_t)) => {
                    let min_dt = Local.timestamp_opt(min_t, 0).single();
                    let max_dt = Local.timestamp_opt(max_t, 0).single();
                    match (min_dt, max_dt) {
                        (Some(a), Some(b)) => {
                            let total_months =
                                ((b.year() - a.year()) * 12 + (b.month() as i32 - a.month() as i32)).max(1);
                            (
                                total_months / 12,
                                total_months % 12,
                                format!("{} — {}", a.year(), b.year()),
                            )
                        }
                        _ => (0, 0, "—".into()),
                    }
                }
                _ => (0, 0, "—".into()),
            };

            let (peak_year, peak_year_count) = year_counts
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(y, c)| (*y, *c))
                .unwrap_or((0, 0));

            let (peak_month, peak_month_count) = year_month_counts
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(&(y, m), &c)| (format!("{y}.{m:02}"), c))
                .unwrap_or_else(|| ("—".into(), 0));

            let (peak_day, peak_day_count) = year_day_counts
                .iter()
                .flat_map(|(&y, days)| days.iter().map(move |(&(m, d), &c)| ((y, m, d), c)))
                .max_by_key(|(_, c)| *c)
                .map(|((y, m, d), c)| (format!("{y}.{m:02}.{d:02}"), c))
                .unwrap_or_else(|| ("—".into(), 0));

            let active_months = year_month_counts.len() as i64;
            let avg_per_month = if active_months > 0 {
                (total_count as f64 / active_months as f64).round() as i64
            } else {
                0
            };

            let monthly_by_year: Vec<YearlyMonthlyItem> = year_counts
                .iter()
                .rev()
                .map(|(year, total)| YearlyMonthlyItem {
                    year: *year,
                    total: *total,
                    total_bytes: *year_bytes.get(year).unwrap_or(&0),
                    months: (1..=12)
                        .map(|m| MonthCountItem {
                            month: m,
                            count: *year_month_counts.get(&(*year, m)).unwrap_or(&0),
                            size_bytes: *year_month_bytes.get(&(*year, m)).unwrap_or(&0),
                        })
                        .collect(),
                })
                .collect();

            let daily_heatmap_by_year: Vec<YearlyHeatmapItem> = year_counts
                .iter()
                .rev()
                .map(|(year, total)| {
                    let days = year_day_counts
                        .get(year)
                        .map(|map| {
                            map.iter()
                                .map(|(&(m, d), &count)| DayCountItem {
                                    date: format!("{year}-{m:02}-{d:02}"),
                                    count,
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    YearlyHeatmapItem {
                        year: *year,
                        total: *total,
                        days,
                    }
                })
                .collect();

            let yearly_distribution: Vec<YearCountItem> = year_counts
                .into_iter()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|(year, count)| YearCountItem { year, count })
                .collect();

            let peak_year_monthly: Vec<MonthCountItem> = if peak_year > 0 {
                (1..=12)
                    .map(|m| MonthCountItem {
                        month: m,
                        count: *year_month_counts.get(&(peak_year, m)).unwrap_or(&0),
                        size_bytes: *year_month_bytes.get(&(peak_year, m)).unwrap_or(&0),
                    })
                    .collect()
            } else {
                (1..=12)
                    .map(|m| MonthCountItem {
                        month: m,
                        count: 0,
                        size_bytes: 0,
                    })
                    .collect()
            };

            let score_distribution: Vec<ScoreBucketItem> = (0..10)
                .map(|idx| {
                    let min = (idx * 10) as i32;
                    let max = ((idx + 1) * 10) as i32;
                    ScoreBucketItem {
                        min,
                        max,
                        label: format!("{min}~{max}"),
                        count: score_bins[idx],
                    }
                })
                .collect();

            let avg_score = if total_scored_count > 0 {
                ((score_sum / total_scored_count as f64) * 10.0).round() as f32 / 10.0
            } else {
                0.0
            };

            Ok(LibraryOverview {
                has_real_data: total_count > 0,
                total_count,
                unreviewed_total,
                total_bytes,
                local_bytes,
                cloud_bytes,
                photos_count,
                photos_bytes,
                videos_count,
                videos_bytes,
                on_this_day_count,
                duplicates_count,
                duplicates_bytes,
                similar_groups_count,
                utility_count,
                utility_bytes,
                screenshots_count,
                screenshots_bytes,
                recordings_count,
                recordings_bytes,
                live_photos_count,
                live_photos_bytes,
                large_videos_count,
                large_videos_bytes,
                week_bucket: TimeBucketStat {
                    total: week_total,
                    pending: week_pending,
                },
                month_bucket: TimeBucketStat {
                    total: month_total,
                    pending: month_pending,
                },
                year_bucket: TimeBucketStat {
                    total: year_total,
                    pending: year_pending,
                },
                usage_items,
                format_breakdown,
                insights: LibraryInsights {
                    span_years,
                    span_months,
                    span_range,
                    peak_year,
                    peak_year_count,
                    peak_month,
                    peak_month_count,
                    peak_day,
                    peak_day_count,
                    avg_per_month,
                    active_months,
                    yearly_distribution,
                    peak_year_monthly,
                    monthly_by_year,
                    score_distribution,
                    vision_scored_count,
                    total_scored_count,
                    avg_score,
                    cleaned_count,
                    video_total_duration_secs: (video_total_duration_secs * 10.0).round() / 10.0,
                    favorite_count,
                    burst_count,
                    orientation,
                    device,
                    hourly_distribution: hourly_bins.to_vec(),
                    weekday_distribution: weekday_bins.to_vec(),
                    top_tags,
                    daily_heatmap_by_year,
                    largest_assets,
                },
                freed_total_bytes,
            })
        })
    }

    pub fn query_category_assets(
        &self,
        category: &str,
        limit: usize,
        offset: usize,
        large_video_threshold_mb: i64,
        only_unreviewed: bool,
    ) -> Result<Vec<MediaAssetDto>, String> {
        if category == "utility" && offset == 0 {
            let per_bucket = (limit / 2).clamp(60, 120);
            return self.query_balanced_utility_assets(per_bucket);
        }
        let filter = AssetQueryFilter {
            category: Some(category.to_string()),
            only_unreviewed: Some(category == "random" && only_unreviewed),
            sort_by: Some(match category {
                "random" => "random".into(),
                "videos" | "largevideos" => "size_desc".into(),
                _ => "date_desc".into(),
            }),
            limit: Some(limit),
            offset: Some(offset),
            large_video_threshold_mb: Some(large_video_threshold_mb),
            ..Default::default()
        };
        Ok(self.query_assets_page(&filter)?.items)
    }

    /// 按废片分类均衡抽样（每个分类各自取最新的 N 条），避免单一高数量分类挤占其他分类卡片。
    fn query_balanced_utility_assets(&self, per_bucket_limit: usize) -> Result<Vec<MediaAssetDto>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "WITH ranked AS (
                     SELECT a.id, a.source_type, COALESCE(a.source_root, '') AS source_root,
                            a.external_id, a.filename, a.format_ext, a.media_type,
                            a.is_cloud_only, a.file_size, a.duration,
                            COALESCE(a.taken_at, a.mtime) AS sort_ts,
                            a.width, a.height, a.media_subtypes, a.scan_stage, a.reviewed,
                            an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0) AS is_utility,
                            an.utility_category, an.utility_reason, an.ocr_summary,
                            an.overall_score,
                            ROW_NUMBER() OVER (
                                PARTITION BY COALESCE(an.utility_category, 'document')
                                ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC
                            ) AS bucket_rank
                     FROM assets a
                     JOIN asset_analysis an ON an.asset_id = a.id
                     WHERE a.deleted_at IS NULL
                       AND COALESCE(an.is_utility, 0) = 1
                 )
                 SELECT id, source_type, source_root, external_id, filename, format_ext,
                        media_type, is_cloud_only, file_size, duration,
                        sort_ts, width, height,
                        media_subtypes, scan_stage, reviewed,
                        aesthetic_score, blur_score, is_utility,
                        utility_category, utility_reason, ocr_summary,
                        overall_score,
                        (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = ranked.id) AS content_tags
                 FROM ranked
                 WHERE bucket_rank <= ?1
                 ORDER BY sort_ts DESC, id DESC",
            )?;
            let rows = stmt
                .query_map(params![per_bucket_limit as i64], map_asset_row)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn query_assets_page(&self, filter: &AssetQueryFilter) -> Result<AssetPageDto, String> {
        let now = Local::now();
        let now_ts = now.timestamp();
        let today_md = format!("{:02}-{:02}", now.month(), now.day());
        let current_year = now.year();
        let week_ago = now_ts - 7 * 86400;
        let month_ago = now_ts - 30 * 86400;
        let year_ago = now_ts - 365 * 86400;
        let large_bytes = filter.large_video_threshold_mb.unwrap_or(300).max(50) * 1024 * 1024;

        let mut conditions: Vec<String> = vec!["a.deleted_at IS NULL".into()];
        let mut bind_values: Vec<Value> = Vec::new();

        if let Some(tags) = filter.content_tags.as_ref().filter(|t| !t.is_empty()) {
            bind_values.push(Value::Text(serde_json::to_string(tags).map_err(|e| e.to_string())?));
            conditions.push("a.id IN (SELECT asset_id FROM asset_tags WHERE tag IN
                (SELECT value FROM json_each(?1)))".into());
        }

        if let Some(ids) = &filter.semantic_ids {
            bind_values.push(Value::Text(serde_json::to_string(ids).map_err(|e| e.to_string())?));
            conditions.push(format!("a.id IN (SELECT value FROM json_each(?{})) AND a.id IN (SELECT asset_id FROM semantic_vectors)", bind_values.len()));
        }

        if let Some(cat) = filter.category.as_deref() {
            match cat {
                "unreviewed" => conditions.push("a.reviewed = 0".into()),
                "onthisday" => {
                    let p_md = bind_values.len() + 1;
                    bind_values.push(Value::Text(today_md));
                    let p_yr = bind_values.len() + 1;
                    bind_values.push(Value::Integer(current_year as i64));
                    conditions.push(format!(
                        "strftime('%m-%d', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') = ?{p_md} AND CAST(strftime('%Y', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') AS INTEGER) < ?{p_yr}"
                    ));
                }
                "week" => {
                    let p = bind_values.len() + 1;
                    bind_values.push(Value::Integer(week_ago));
                    conditions.push(format!("COALESCE(a.taken_at, a.mtime) >= ?{p}"));
                }
                "month" => {
                    let p = bind_values.len() + 1;
                    bind_values.push(Value::Integer(month_ago));
                    conditions.push(format!("COALESCE(a.taken_at, a.mtime) >= ?{p}"));
                }
                "year" => {
                    let p = bind_values.len() + 1;
                    bind_values.push(Value::Integer(year_ago));
                    conditions.push(format!("COALESCE(a.taken_at, a.mtime) >= ?{p}"));
                }
                "videos" => conditions.push("a.media_type = 'video'".into()),
                "largevideos" => {
                    let p = bind_values.len() + 1;
                    bind_values.push(Value::Integer(large_bytes));
                    conditions.push(format!("a.media_type = 'video' AND a.file_size >= ?{p}"));
                }
                "screenshots" => conditions.push("(a.media_subtypes & 2) != 0".into()),
                "recordings" => conditions.push("(a.media_subtypes & 32) != 0".into()),
                "livephotos" => conditions.push("(a.media_subtypes & 1) != 0".into()),
                "duplicates" => conditions.push(
                    "a.id IN (SELECT asset_id FROM asset_groups WHERE group_type IN ('exact', 'cloud_dup') AND is_recommended = 0)".into(),
                ),
                "utility" => conditions.push("COALESCE(an.is_utility, 0) = 1".into()),
                _ => {}
            }
        }

        if let Some(root) = filter.source_root.as_deref().filter(|s| !s.is_empty()) {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Text(root.to_string()));
            conditions.push(format!("a.source_root = ?{p}"));
        }

        if let Some(mt) = filter.media_type.as_deref() {
            match mt {
                "image" => conditions.push("a.media_type = 'image'".into()),
                "video" => conditions.push("a.media_type = 'video'".into()),
                "screenshot" => conditions.push("(a.media_subtypes & 2) != 0".into()),
                _ => {}
            }
        }

        if filter.only_unreviewed.unwrap_or(false) {
            if filter.category.as_deref() == Some("random") {
                let p = bind_values.len() + 1;
                bind_values.push(Value::Integer(now_ts));
                conditions.push(format!(
                    "COALESCE(a.is_locked, 0) = 0 AND ((a.cooldown_until IS NULL AND a.reviewed = 0) OR (a.cooldown_until IS NOT NULL AND a.cooldown_until <= ?{p}))"
                ));
            } else {
                conditions.push("a.reviewed = 0".into());
            }
        }

        if let Some(kw) = filter.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Text(format!("%{kw}%")));
            conditions.push(format!("a.filename LIKE ?{p}"));
        }

        if filter.score_min.is_some() || filter.score_max.is_some() {
            conditions.push("a.media_type = 'image' AND an.overall_score IS NOT NULL".into());
            if let Some(smin) = filter.score_min {
                let p = bind_values.len() + 1;
                bind_values.push(Value::Real(smin as f64));
                conditions.push(format!("an.overall_score >= ?{p}"));
            }
            if let Some(smax) = filter.score_max {
                let p = bind_values.len() + 1;
                bind_values.push(Value::Real(smax as f64));
                if smax >= 100.0 {
                    conditions.push(format!("an.overall_score <= ?{p}"));
                } else {
                    conditions.push(format!("an.overall_score < ?{p}"));
                }
            }
        }

        if let Some(tstart) = filter.taken_start {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Integer(tstart));
            conditions.push(format!("COALESCE(a.taken_at, a.mtime) >= ?{p}"));
        }

        if let Some(tend) = filter.taken_end {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Integer(tend));
            conditions.push(format!("COALESCE(a.taken_at, a.mtime) < ?{p}"));
        }

        if let Some(hour) = filter.taken_hour {
            if hour <= 23 {
                let p = bind_values.len() + 1;
                bind_values.push(Value::Integer(hour as i64));
                conditions.push(format!(
                    "COALESCE(a.taken_at, a.mtime) > 0 AND CAST(strftime('%H', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') AS INTEGER) = ?{p}"
                ));
            }
        }

        if let Some(weekday) = filter.taken_weekday {
            if weekday <= 6 {
                let sqlite_wd = ((weekday + 1) % 7) as i64;
                let p = bind_values.len() + 1;
                bind_values.push(Value::Integer(sqlite_wd));
                conditions.push(format!(
                    "COALESCE(a.taken_at, a.mtime) > 0 AND CAST(strftime('%w', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') AS INTEGER) = ?{p}"
                ));
            }
        }

        let where_sql = conditions.join(" AND ");
        let order_sql = match filter.sort_by.as_deref() {
            Some("random") => "ORDER BY RANDOM()",
            Some("size_desc") => "ORDER BY a.file_size DESC, a.id DESC",
            Some("score_desc") => "ORDER BY COALESCE(an.overall_score, -1) DESC, a.id DESC",
            _ => "ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC",
        };

        let limit_i64 = filter.limit.unwrap_or(200).min(1000) as i64;
        let offset_i64 = filter.offset.unwrap_or(0) as i64;

        let count_sql = format!(
            "SELECT COUNT(*)
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE {where_sql}"
        );

        let limit_idx = bind_values.len() + 1;
        let offset_idx = bind_values.len() + 2;
        let query_sql = format!(
            "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                    a.media_type, a.is_cloud_only, a.file_size, a.duration,
                    COALESCE(a.taken_at, a.mtime), a.width, a.height,
                    a.media_subtypes, a.scan_stage, a.reviewed,
                    an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                    an.utility_category, an.utility_reason, an.ocr_summary,
                    an.overall_score,
                    (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS content_tags,
                    COALESCE(a.keep_count, 0) AS keep_count,
                    a.cooldown_until AS cooldown_until,
                    COALESCE(a.is_locked, 0) AS is_locked
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE {where_sql}
             {order_sql}
             LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        );

        self.with_read_conn(|conn| {
            let total_count: i64 =
                conn.query_row(&count_sql, params_from_iter(bind_values.iter()), |r| r.get(0))?;

            let mut full_params = bind_values;
            full_params.push(Value::Integer(limit_i64));
            full_params.push(Value::Integer(offset_i64));

            let mut stmt = conn.prepare(&query_sql)?;
            let items = stmt
                .query_map(params_from_iter(full_params.iter()), map_asset_row)?
                .collect::<Result<Vec<_>, _>>()?;

            Ok(AssetPageDto { items, total_count })
        })
    }

    /// 按 external_id 集合分批查询已建库资产（用于按系统相册精准过滤展示，规避 SQLite 参数上限）。
    pub fn query_assets_by_external_ids(
        &self,
        source_type: &str,
        external_ids: &[String],
        limit: usize,
    ) -> Result<Vec<MediaAssetDto>, String> {
        if external_ids.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let mut results: Vec<MediaAssetDto> = Vec::new();
        self.with_conn(|conn| {
            for chunk in external_ids.chunks(400) {
                let mut placeholders = Vec::with_capacity(chunk.len());
                let mut params_vec: Vec<Value> = Vec::with_capacity(chunk.len() + 1);
                params_vec.push(Value::Text(source_type.to_string()));
                for (idx, ext_id) in chunk.iter().enumerate() {
                    placeholders.push(format!("?{}", idx + 2));
                    params_vec.push(Value::Text(ext_id.clone()));
                }
                let sql = format!(
                    "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                            a.media_type, a.is_cloud_only, a.file_size, a.duration,
                            COALESCE(a.taken_at, a.mtime), a.width, a.height,
                            a.media_subtypes, a.scan_stage, a.reviewed,
                            an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                            an.utility_category, an.utility_reason, an.ocr_summary,
                            an.overall_score,
                        (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id=a.id) AS content_tags
                     FROM assets a
                     LEFT JOIN asset_analysis an ON an.asset_id = a.id
                     WHERE a.deleted_at IS NULL
                       AND a.source_type = ?1
                       AND a.external_id IN ({})",
                    placeholders.join(", ")
                );
                let mut stmt = conn.prepare(&sql)?;
                let batch = stmt
                    .query_map(params_from_iter(params_vec.iter()), map_asset_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                results.extend(batch);
            }
            Ok(())
        })?;

        results.sort_by(|a, b| b.taken_at.cmp(&a.taken_at).then_with(|| b.id.cmp(&a.id)));
        results.dedup_by_key(|a| a.id);
        results.truncate(limit);
        Ok(results)
    }

    pub fn query_asset_groups(
        &self,
        group_type_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AssetGroupDto>, String> {
        self.query_asset_groups_page(group_type_filter, limit, 0)
    }

    pub fn query_asset_groups_page(
        &self,
        group_type_filter: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<AssetGroupDto>, String> {
        self.with_read_conn(|conn| {
            // 分页前排除已不足两项的组，保证偏移量与实际返回组数一致。
            let mut groups = conn.prepare(
                "SELECT g.group_id, g.group_type
                 FROM asset_groups g
                 JOIN assets a ON a.id = g.asset_id
                 WHERE a.deleted_at IS NULL AND (?1 IS NULL OR g.group_type = ?1)
                 GROUP BY g.group_id HAVING COUNT(*) >= 2
                 ORDER BY g.group_id ASC
                 LIMIT ?2 OFFSET ?3",
            )?;
            let group_ids = groups
                .query_map(params![group_type_filter, limit as i64, offset as i64], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;

            if group_ids.is_empty() {
                return Ok(Vec::new());
            }

            // 单次批量拉取本页所有分组的成员，消除 N+1 SQL 查询。
            let mut members_by_group: std::collections::HashMap<i64, Vec<GroupMemberDto>> =
                std::collections::HashMap::with_capacity(group_ids.len());
            for chunk in group_ids.chunks(400) {
                let placeholders: Vec<String> = (1..=chunk.len()).map(|i| format!("?{i}")).collect();
                let sql = format!(
                    "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                            a.media_type, a.is_cloud_only, a.file_size, a.duration,
                            COALESCE(a.taken_at, a.mtime), a.width, a.height,
                            a.media_subtypes, a.scan_stage, a.reviewed,
                            an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                            an.utility_category, an.utility_reason, an.ocr_summary,
                            an.overall_score,
                            g.best_score, g.is_recommended, g.reason_tags,
                            (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id=a.id) AS content_tags,
                            g.group_id
                     FROM asset_groups g
                     JOIN assets a ON a.id = g.asset_id
                     LEFT JOIN asset_analysis an ON an.asset_id = a.id
                     WHERE g.group_id IN ({}) AND a.deleted_at IS NULL
                     ORDER BY g.group_id ASC, g.is_recommended DESC, g.best_score DESC, a.file_size DESC",
                    placeholders.join(", ")
                );
                let params_vec: Vec<Value> = chunk.iter().map(|(gid, _)| Value::Integer(*gid)).collect();
                let mut member_stmt = conn.prepare(&sql)?;
                let rows = member_stmt.query_map(params_from_iter(params_vec.iter()), |row| {
                    let asset = map_asset_row(row)?;
                    let best_score: f32 = row.get(23)?;
                    let is_recommended = row.get::<_, i32>(24)? != 0;
                    let tags_raw: String = row.get(25)?;
                    let reason_tags: Vec<String> =
                        serde_json::from_str(&tags_raw).unwrap_or_default();
                    let gid: i64 = row.get(27)?;
                    Ok((
                        gid,
                        GroupMemberDto {
                            asset,
                            best_score,
                            is_recommended,
                            reason_tags,
                        },
                    ))
                })?;
                for row in rows {
                    let (gid, member) = row?;
                    members_by_group.entry(gid).or_default().push(member);
                }
            }

            let mut result = Vec::with_capacity(group_ids.len());
            for (group_id, group_type) in group_ids {
                let Some(members) = members_by_group.remove(&group_id) else {
                    continue;
                };
                if members.len() < 2 {
                    continue;
                }
                let reclaimable_bytes: i64 = members
                    .iter()
                    .filter(|m| !m.is_recommended)
                    .map(|m| m.asset.file_size)
                    .sum();

                result.push(AssetGroupDto {
                    group_id,
                    group_type,
                    reclaimable_bytes,
                    members,
                });
            }

            Ok(result)
        })
    }

    pub fn mark_assets_deleted(
        &self,
        entries: &[(i64, String, String, i64, bool)],
        category: &str,
    ) -> Result<(), String> {
        let now = Utc::now().timestamp();
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut upd = tx.prepare_cached("UPDATE assets SET deleted_at = ?2 WHERE id = ?1")?;
                let mut log = tx.prepare_cached(
                    "INSERT INTO cleanup_logs (asset_id, external_id, filename, source_type, file_size, is_cloud_only, category, cleaned_at)
                     VALUES (?1, ?2, (SELECT filename FROM assets WHERE id = ?1), ?3, ?4, ?5, ?6, ?7)",
                )?;
                for (id, external_id, source_type, file_size, is_cloud_only) in entries {
                    upd.execute(params![id, now])?;
                    log.execute(params![
                        id,
                        external_id,
                        source_type,
                        file_size,
                        i32::from(*is_cloud_only),
                        category,
                        now
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// 写入单张图片的完整 OCR 文本，并同步更新 FTS5 索引（ocr_status: 1=有文字, 2=已识别无文字）。
    pub fn upsert_asset_ocr_text(
        &self,
        asset_id: i64,
        ocr_text_raw: Option<&str>,
    ) -> Result<(), String> {
        let ocr_full: Option<String> = ocr_text_raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(4000).collect());
        let ocr_short: Option<String> = ocr_full
            .as_deref()
            .map(|s| s.chars().take(240).collect());
        let status: i32 = if ocr_full.is_some() { 1 } else { 2 };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, ocr_summary, ocr_text, ocr_status)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   ocr_summary = COALESCE(excluded.ocr_summary, asset_analysis.ocr_summary),
                   ocr_text = excluded.ocr_text,
                   ocr_status = excluded.ocr_status",
                params![asset_id, ocr_short, ocr_full, status],
            )?;
            Ok(())
        })
    }

    /// 批量写入单批图片的 OCR 文本（合并为单事务提交，降低 WAL 写锁竞争）。
    pub fn upsert_asset_ocr_text_batch(
        &self,
        items: &[(i64, Option<String>)],
    ) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO asset_analysis (asset_id, ocr_summary, ocr_text, ocr_status)
                     SELECT id, ?2, ?3, ?4 FROM assets WHERE id = ?1 AND deleted_at IS NULL
                     ON CONFLICT(asset_id) DO UPDATE SET
                       ocr_summary = COALESCE(excluded.ocr_summary, asset_analysis.ocr_summary),
                       ocr_text = excluded.ocr_text,
                       ocr_status = excluded.ocr_status",
                )?;
                for (asset_id, raw) in items {
                    let ocr_full: Option<String> = raw
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.chars().take(4000).collect());
                    let ocr_short: Option<String> = ocr_full
                        .as_deref()
                        .map(|s| s.chars().take(240).collect());
                    let status: i32 = if ocr_full.is_some() { 1 } else { 2 };
                    stmt.execute(params![asset_id, ocr_short, ocr_full, status])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// 读取指定资产已缓存的完整 OCR 文本与状态。
    pub fn get_asset_ocr_cached(&self, asset_id: i64) -> Result<(Option<String>, i32), String> {
        self.with_read_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT COALESCE(ocr_text, ocr_summary), COALESCE(ocr_status, 0)
                     FROM asset_analysis WHERE asset_id = ?1",
                    params![asset_id],
                    |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i32>(1)?)),
                )
                .optional()?;
            Ok(row.unwrap_or((None, 0)))
        })
    }

    /// 统计当前照片库的 OCR 索引覆盖进度：(total_images, indexed_count, with_text_count, pending_local_count)。
    pub fn get_ocr_index_counts(&self) -> Result<(i64, i64, i64, i64), String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT
                    COUNT(*),
                    SUM(CASE WHEN COALESCE(an.ocr_status, 0) > 0 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN COALESCE(an.ocr_status, 0) = 1 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN COALESCE(an.ocr_status, 0) = 0 AND a.is_cloud_only = 0 THEN 1 ELSE 0 END)
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL AND a.media_type = 'image'",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                        r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    ))
                },
            )
        })
    }

    /// 优先加载截图与近期本地图片，用于后台批量 OCR 回填（跳过纯云端原图，绝不触发 iCloud 下载）。
    pub fn load_images_for_ocr_backfill(
        &self,
        screenshots_only: bool,
    ) -> Result<Vec<(i64, String, String)>, String> {
        self.with_conn(|conn| {
            let shot_filter = if screenshots_only {
                "AND (COALESCE(a.media_subtypes, 0) & 2) != 0"
            } else {
                ""
            };
            let sql = format!(
                "SELECT a.id, a.source_type, a.external_id
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL
                   AND a.media_type = 'image'
                   AND a.is_cloud_only = 0
                   AND COALESCE(an.ocr_status, 0) = 0
                   {shot_filter}
                 ORDER BY (COALESCE(a.media_subtypes, 0) & 2) DESC,
                          COALESCE(a.taken_at, a.mtime) DESC,
                          a.id DESC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// 按资产 ID 集合批量水合 MediaAssetDto（供混合搜索引擎使用）。
    pub fn query_assets_by_ids(&self, ids: &[i64]) -> Result<Vec<MediaAssetDto>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut results: Vec<MediaAssetDto> = Vec::with_capacity(ids.len());
        self.with_read_conn(|conn| {
            for chunk in ids.chunks(400) {
                let mut placeholders = Vec::with_capacity(chunk.len());
                let mut params_vec: Vec<Value> = Vec::with_capacity(chunk.len());
                for (idx, &id) in chunk.iter().enumerate() {
                    placeholders.push(format!("?{}", idx + 1));
                    params_vec.push(Value::Integer(id));
                }
                let sql = format!(
                    "SELECT a.id, a.source_type, COALESCE(a.source_root, ''), a.external_id, a.filename, a.format_ext,
                            a.media_type, a.is_cloud_only, a.file_size, a.duration,
                            COALESCE(a.taken_at, a.mtime), a.width, a.height,
                            a.media_subtypes, a.scan_stage, a.reviewed,
                            an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                            an.utility_category, an.utility_reason, an.ocr_summary,
                            an.overall_score,
                            (SELECT json_group_array(tag) FROM asset_tags WHERE asset_id = a.id) AS content_tags,
                            COALESCE(a.keep_count, 0) AS keep_count,
                            a.cooldown_until AS cooldown_until,
                            COALESCE(a.is_locked, 0) AS is_locked
                     FROM assets a
                     LEFT JOIN asset_analysis an ON an.asset_id = a.id
                     WHERE a.deleted_at IS NULL
                       AND a.id IN ({})",
                    placeholders.join(", ")
                );
                let mut stmt = conn.prepare(&sql)?;
                let batch = stmt
                    .query_map(params_from_iter(params_vec.iter()), map_asset_row)?
                    .collect::<Result<Vec<_>, _>>()?;
                results.extend(batch);
            }
            Ok(())
        })?;
        Ok(results)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
        })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
    }
}

fn map_scan_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetScanRow> {
    Ok(AssetScanRow {
        id: row.get(0)?,
        source_type: row.get(1)?,
        source_root: row.get(2)?,
        external_id: row.get(3)?,
        filename: row.get(4)?,
        format_ext: row.get(25)?,
        media_type: row.get(5)?,
        is_cloud_only: row.get::<_, i32>(6)? != 0,
        file_size: row.get(7)?,
        duration: row.get(8)?,
        taken_at: row.get(9)?,
        width: row.get(10)?,
        height: row.get(11)?,
        media_subtypes: row.get::<_, i64>(12)? as u32,
        content_id: row.get(13)?,
        phash: row.get(14)?,
        scan_stage: row.get(15)?,
        aesthetic_score: row.get(16)?,
        blur_score: row.get(17)?,
        exposure_score: row.get(18)?,
        has_face: row.get::<_, i32>(19)? != 0,
        face_quality: row.get(20)?,
        has_closed_eye: row.get::<_, i32>(21)? != 0,
        has_smile: row.get::<_, i32>(22)? != 0,
        is_utility: row.get::<_, i32>(23)? != 0,
        overall_score: row.get(24)?,
    })
}

fn map_asset_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaAssetDto> {
    let id: i64 = row.get(0)?;
    let keep_count = match row.as_ref().column_index("keep_count") {
        Ok(idx) => row.get::<_, i32>(idx).unwrap_or(0),
        Err(_) => 0,
    };
    let cooldown_until = match row.as_ref().column_index("cooldown_until") {
        Ok(idx) => row.get::<_, Option<i64>>(idx).unwrap_or(None),
        Err(_) => None,
    };
    let is_locked = match row.as_ref().column_index("is_locked") {
        Ok(idx) => row.get::<_, i32>(idx).unwrap_or(0) != 0,
        Err(_) => false,
    };
    Ok(MediaAssetDto {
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
        keep_count,
        cooldown_until,
        is_locked,
        aesthetic_score: row.get(16)?,
        blur_score: row.get(17)?,
        overall_score: row.get(22)?,
        is_utility: row.get::<_, i32>(18)? != 0,
        utility_category: row.get(19)?,
        utility_reason: row.get(20)?,
        ocr_summary: row.get(21)?,
        content_tags: match row.as_ref().column_index("content_tags") {
            Ok(index) => serde_json::from_str(&row.get::<_, String>(index)?).unwrap_or_default(),
            Err(_) => Vec::new(),
        },
        thumb_url: crate::protocol::thumb::thumb_url(id),
        recommend_score: None,
        recommend_reasons: None,
        recommend_mode: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::path::Path;

    #[test]
    fn filter_by_taken_hour_and_weekday_matches_overview_bins() {
        let db = Database::open(Path::new(":memory:")).expect("open memory db");

        // 使用本地时区构造确定日期：2026-12-21 为周一、2026-12-26 为周六、2026-12-27 为周日
        let mon_00 = Local
            .with_ymd_and_hms(2026, 12, 21, 0, 15, 0)
            .single()
            .expect("mon 00:15")
            .timestamp();
        let sat_19 = Local
            .with_ymd_and_hms(2026, 12, 26, 19, 30, 0)
            .single()
            .expect("sat 19:30")
            .timestamp();
        let sun_19 = Local
            .with_ymd_and_hms(2026, 12, 27, 19, 45, 0)
            .single()
            .expect("sun 19:45")
            .timestamp();

        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO assets (id, external_id, source_type, filename, file_size, mtime, taken_at)
                 VALUES (1, 'mon-00', 'local', 'mon_00.jpg', 100, ?1, ?1),
                        (2, 'sat-19', 'local', 'sat_19.jpg', 100, ?2, ?2),
                        (3, 'sun-19', 'local', 'sun_19.jpg', 100, ?3, ?3),
                        (4, 'zero-ts', 'local', 'zero_ts.jpg', 100, 0, 0)",
                params![mon_00, sat_19, sun_19],
            )?;
            Ok(())
        })
        .expect("insert sample assets");

        let overview = db.get_library_overview(300).expect("get overview");
        assert_eq!(overview.insights.hourly_distribution[0], 1);
        assert_eq!(overview.insights.hourly_distribution[19], 2);
        assert_eq!(overview.insights.weekday_distribution[0], 1);
        assert_eq!(overview.insights.weekday_distribution[5], 1);
        assert_eq!(overview.insights.weekday_distribution[6], 1);

        let hour_0 = db
            .query_assets_page(&AssetQueryFilter {
                taken_hour: Some(0),
                ..Default::default()
            })
            .expect("query hour 0");
        assert_eq!(hour_0.total_count, 1);
        assert_eq!(hour_0.items[0].id, 1);

        let hour_19 = db
            .query_assets_page(&AssetQueryFilter {
                taken_hour: Some(19),
                ..Default::default()
            })
            .expect("query hour 19");
        assert_eq!(hour_19.total_count, 2);

        let wd_mon = db
            .query_assets_page(&AssetQueryFilter {
                taken_weekday: Some(0),
                ..Default::default()
            })
            .expect("query monday");
        assert_eq!(wd_mon.total_count, 1);
        assert_eq!(wd_mon.items[0].id, 1);

        let wd_sat = db
            .query_assets_page(&AssetQueryFilter {
                taken_weekday: Some(5),
                ..Default::default()
            })
            .expect("query saturday");
        assert_eq!(wd_sat.total_count, 1);
        assert_eq!(wd_sat.items[0].id, 2);

        let wd_sun = db
            .query_assets_page(&AssetQueryFilter {
                taken_weekday: Some(6),
                ..Default::default()
            })
            .expect("query sunday");
        assert_eq!(wd_sun.total_count, 1);
        assert_eq!(wd_sun.items[0].id, 3);

        let combined = db
            .query_assets_page(&AssetQueryFilter {
                taken_hour: Some(19),
                taken_weekday: Some(5),
                ..Default::default()
            })
            .expect("query sat 19");
        assert_eq!(combined.total_count, 1);
        assert_eq!(combined.items[0].id, 2);
    }

    #[test]
    fn cleanup_logs_preserve_photokit_filename_and_avoid_001_fallback() {
        let db = Database::open(std::path::Path::new(":memory:")).expect("open db");
        let ext_id = "A1B2C3D4-E5F6-7890-ABCD-EF1234567890/L0/001".to_string();
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO assets (id, source_type, external_id, filename, format_ext, media_type, file_size, mtime)
                 VALUES (10, 'photokit', ?1, 'IMG_2048.HEIC', 'heic', 'image', 133120, 1700000000)",
                params![ext_id],
            )?;
            Ok(())
        })
        .unwrap();

        db.mark_assets_deleted(&[(10, ext_id.clone(), "photokit".into(), 133120, false)], "swipe")
            .unwrap();

        // 即使清空 assets 表，cleanup_logs 仍保留真实文件名
        db.with_conn(|conn| {
            conn.execute("DELETE FROM assets", [])?;
            // 模拟一条历史无 filename 且无 assets 关联的 PhotoKit 记录
            conn.execute(
                "INSERT INTO cleanup_logs (asset_id, external_id, source_type, file_size, is_cloud_only, category, cleaned_at)
                 VALUES (999, 'DEAD-BEEF/L0/001', 'photokit', 4096, 0, 'swipe', 1699999999)",
                [],
            )?;
            Ok(())
        })
        .unwrap();

        let logs = db.list_cleanup_logs(10).unwrap();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].filename, "IMG_2048.HEIC");
        assert_eq!(logs[1].filename, "系统相册照片");
    }
}
