use crate::db::Database;
use crate::scanner::MediaDescriptor;
use chrono::{Datelike, Local, TimeZone, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// media_subtypes 位掩码定义（对齐架构方案 6.1 节）
pub const SUBTYPE_LIVE_PHOTO: u32 = 1 << 0;
pub const SUBTYPE_SCREENSHOT: u32 = 1 << 1;
pub const SUBTYPE_BURST: u32 = 1 << 2;
pub const SUBTYPE_RAW: u32 = 1 << 3;
pub const SUBTYPE_FAVORITE: u32 = 1 << 4;
pub const SUBTYPE_SCREEN_RECORDING: u32 = 1 << 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaAssetDto {
    pub id: i64,
    pub source_type: String,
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
    pub aesthetic_score: Option<f32>,
    pub blur_score: Option<f32>,
    pub is_utility: bool,
    pub utility_category: Option<String>,
    pub utility_reason: Option<String>,
    pub ocr_summary: Option<String>,
    pub thumb_url: String,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryOverview {
    pub has_real_data: bool,
    pub total_count: i64,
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
}

#[derive(Debug, Clone)]
pub struct AssetScanRow {
    pub id: i64,
    pub source_type: String,
    pub external_id: String,
    pub filename: String,
    pub media_type: String,
    pub is_cloud_only: bool,
    pub file_size: i64,
    pub taken_at: i64,
    pub width: i32,
    pub height: i32,
    pub media_subtypes: u32,
    pub phash: Option<i64>,
    pub scan_stage: i32,
    pub aesthetic_score: Option<f32>,
    pub blur_score: Option<f32>,
    pub exposure_score: Option<f32>,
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
                "SELECT id, source_type, path_or_id, display_name, last_scanned_at, asset_count
                 FROM scan_sources ORDER BY last_scanned_at DESC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(ScanSourceDto {
                        id: row.get(0)?,
                        source_type: row.get(1)?,
                        path_or_id: row.get(2)?,
                        display_name: row.get(3)?,
                        last_scanned_at: row.get(4)?,
                        asset_count: row.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// Stage 0 批量增量入库：相同 (external_id, file_size, mtime) 跳过，保留已有扫描阶段进度。
    pub fn upsert_assets_batch(&self, items: &[MediaDescriptor]) -> Result<(usize, usize), String> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut inserted_or_updated = 0usize;
            let mut skipped = 0usize;

            {
                let mut select_stmt = tx.prepare_cached(
                    "SELECT file_size, mtime, deleted_at FROM assets WHERE external_id = ?1",
                )?;
                let mut insert_stmt = tx.prepare_cached(
                    "INSERT INTO assets (
                        source_type, external_id, filename, format_ext, media_type,
                        is_cloud_only, file_size, duration, mtime, taken_at,
                        width, height, media_subtypes, content_id, scan_stage
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0)
                    ON CONFLICT(external_id) DO UPDATE SET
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
                        scan_stage = 0,
                        deleted_at = NULL",
                )?;

                for item in items {
                    let existing: Option<(i64, i64, Option<i64>)> = select_stmt
                        .query_row(params![item.external_id], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                        })
                        .optional()?;

                    if let Some((old_size, old_mtime, deleted_at)) = existing {
                        if old_size == item.file_size && old_mtime == item.mtime && deleted_at.is_none() {
                            skipped += 1;
                            continue;
                        }
                    }

                    insert_stmt.execute(params![
                        item.source_type,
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

    pub fn load_active_assets_for_pipeline(&self) -> Result<Vec<AssetScanRow>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.source_type, a.external_id, a.filename, a.media_type, a.is_cloud_only,
                        a.file_size, COALESCE(a.taken_at, a.mtime), a.width, a.height, a.media_subtypes,
                        a.phash, a.scan_stage, an.aesthetic_score, an.blur_score, an.exposure_score
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL
                 ORDER BY a.id ASC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(AssetScanRow {
                        id: row.get(0)?,
                        source_type: row.get(1)?,
                        external_id: row.get(2)?,
                        filename: row.get(3)?,
                        media_type: row.get(4)?,
                        is_cloud_only: row.get::<_, i32>(5)? != 0,
                        file_size: row.get(6)?,
                        taken_at: row.get(7)?,
                        width: row.get(8)?,
                        height: row.get(9)?,
                        media_subtypes: row.get::<_, i64>(10)? as u32,
                        phash: row.get(11)?,
                        scan_stage: row.get(12)?,
                        aesthetic_score: row.get(13)?,
                        blur_score: row.get(14)?,
                        exposure_score: row.get(15)?,
                    })
                })?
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
                "INSERT INTO asset_analysis (asset_id, blur_score, exposure_score)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   blur_score = excluded.blur_score,
                   exposure_score = excluded.exposure_score",
                params![asset_id, blur_score, exposure_score],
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
        ocr_summary: Option<&str>,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO asset_analysis (
                    asset_id, aesthetic_score, is_utility, has_barcode,
                    top_labels, ocr_summary, utility_category, utility_reason
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(asset_id) DO UPDATE SET
                    aesthetic_score = COALESCE(excluded.aesthetic_score, asset_analysis.aesthetic_score),
                    is_utility = excluded.is_utility,
                    has_barcode = excluded.has_barcode,
                    top_labels = COALESCE(excluded.top_labels, asset_analysis.top_labels),
                    ocr_summary = COALESCE(excluded.ocr_summary, asset_analysis.ocr_summary),
                    utility_category = excluded.utility_category,
                    utility_reason = excluded.utility_reason",
                params![
                    asset_id,
                    aesthetic_score,
                    i32::from(is_utility),
                    i32::from(has_barcode),
                    top_labels_json,
                    ocr_summary,
                    utility_category,
                    utility_reason
                ],
            )?;
            conn.execute(
                "UPDATE assets SET scan_stage = MAX(scan_stage, 3) WHERE id = ?1",
                params![asset_id],
            )?;
            Ok(())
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

    pub fn get_asset_source_info(&self, asset_id: i64) -> Result<Option<(String, String, String, bool)>, String> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT source_type, external_id, media_type, is_cloud_only
                 FROM assets WHERE id = ?1 AND deleted_at IS NULL",
                params![asset_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i32>(3)? != 0,
                    ))
                },
            )
            .optional()
        })
    }

    pub fn get_library_overview(&self, large_video_threshold_mb: i64) -> Result<LibraryOverview, String> {
        let large_threshold_bytes = large_video_threshold_mb.max(50) * 1024 * 1024;
        let now = Local::now();
        let now_ts = now.timestamp();
        let week_ago = now_ts - 7 * 86400;
        let month_ago = now_ts - 30 * 86400;
        let year_ago = now_ts - 365 * 86400;
        let today_md = format!("{:02}-{:02}", now.month(), now.day());
        let current_year = now.year();

        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.media_type, a.is_cloud_only, a.file_size,
                        COALESCE(a.taken_at, a.mtime), a.media_subtypes, a.format_ext, a.reviewed,
                        COALESCE(an.is_utility, 0)
                 FROM assets a
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE a.deleted_at IS NULL",
            )?;

            let mut total_count = 0i64;
            let mut total_bytes = 0i64;
            let mut local_bytes = 0i64;
            let mut cloud_bytes = 0i64;
            let mut photos_count = 0i64;
            let mut photos_bytes = 0i64;
            let mut videos_count = 0i64;
            let mut videos_bytes = 0i64;
            let mut on_this_day_count = 0i64;
            let mut utility_count = 0i64;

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
            let mut month_counts: BTreeMap<String, i64> = BTreeMap::new();
            let mut day_counts: BTreeMap<String, i64> = BTreeMap::new();
            let mut year_month_counts: BTreeMap<(i32, u32), i64> = BTreeMap::new();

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
                ))
            })?;

            for row_res in rows {
                let (media_type, is_cloud, file_size, taken_at, subtypes, format_ext, reviewed, is_util) =
                    row_res?;

                total_count += 1;
                total_bytes += file_size;
                if is_cloud {
                    cloud_bytes += file_size;
                } else {
                    local_bytes += file_size;
                }

                if media_type == "video" {
                    videos_count += 1;
                    videos_bytes += file_size;
                    video_fmt_bytes += file_size;
                    video_fmt_count += 1;
                    if file_size >= large_threshold_bytes {
                        large_videos_count += 1;
                        large_videos_bytes += file_size;
                    }
                } else {
                    photos_count += 1;
                    photos_bytes += file_size;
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
                if is_util {
                    utility_count += 1;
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
                        *month_counts.entry(format!("{y}.{m:02}")).or_insert(0) += 1;
                        *day_counts.entry(format!("{y}.{m:02}.{d:02}")).or_insert(0) += 1;
                        *year_month_counts.entry((y, m)).or_insert(0) += 1;
                        if y < current_year && format!("{m:02}-{d:02}") == today_md {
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
                "SELECT COUNT(DISTINCT g.group_id)
                 FROM asset_groups g
                 JOIN assets a ON a.id = g.asset_id
                 WHERE a.deleted_at IS NULL",
                [],
                |r| r.get(0),
            )?;

            let freed_total_bytes: i64 = conn.query_row(
                "SELECT COALESCE(SUM(file_size), 0) FROM cleanup_logs",
                [],
                |r| r.get(0),
            )?;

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
                    percent: (video_fmt_bytes as f64 / denom) * 100.0,
                },
                FormatBreakdownItem {
                    id: "heic".into(),
                    label: "HEIC / HEIF 高效照片".into(),
                    size_bytes: heic_fmt_bytes,
                    count: heic_fmt_count,
                    percent: (heic_fmt_bytes as f64 / denom) * 100.0,
                },
                FormatBreakdownItem {
                    id: "png".into(),
                    label: "PNG 截图与无损图片".into(),
                    size_bytes: png_fmt_bytes,
                    count: png_fmt_count,
                    percent: (png_fmt_bytes as f64 / denom) * 100.0,
                },
                FormatBreakdownItem {
                    id: "other".into(),
                    label: "JPG / RAW 与其他照片".into(),
                    size_bytes: other_fmt_bytes,
                    count: other_fmt_count,
                    percent: (other_fmt_bytes as f64 / denom) * 100.0,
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
                .unwrap_or((current_year, 0));

            let (peak_month, peak_month_count) = month_counts
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(m, c)| (m.clone(), *c))
                .unwrap_or_else(|| ("—".into(), 0));

            let (peak_day, peak_day_count) = day_counts
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(d, c)| (d.clone(), *c))
                .unwrap_or_else(|| ("—".into(), 0));

            let active_months = month_counts.len() as i64;
            let avg_per_month = if active_months > 0 {
                (total_count as f64 / active_months as f64).round() as i64
            } else {
                0
            };

            let yearly_distribution: Vec<YearCountItem> = year_counts
                .into_iter()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|(year, count)| YearCountItem { year, count })
                .collect();

            let peak_year_monthly: Vec<MonthCountItem> = (1..=12)
                .map(|m| MonthCountItem {
                    month: m,
                    count: *year_month_counts.get(&(peak_year, m)).unwrap_or(&0),
                })
                .collect();

            Ok(LibraryOverview {
                has_real_data: total_count > 0,
                total_count,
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
    ) -> Result<Vec<MediaAssetDto>, String> {
        let now = Local::now();
        let now_ts = now.timestamp();
        let today_md = format!("{:02}-{:02}", now.month(), now.day());
        let current_year = now.year();
        let week_ago = now_ts - 7 * 86400;
        let month_ago = now_ts - 30 * 86400;
        let year_ago = now_ts - 365 * 86400;
        let large_bytes = large_video_threshold_mb.max(50) * 1024 * 1024;
        let limit_i64 = limit.min(500) as i64;
        let offset_i64 = offset as i64;

        let where_clause = match category {
            "random" => "a.deleted_at IS NULL AND a.reviewed = 0",
            "onthisday" => {
                "a.deleted_at IS NULL AND strftime('%m-%d', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') = ?4 AND CAST(strftime('%Y', COALESCE(a.taken_at, a.mtime), 'unixepoch', 'localtime') AS INTEGER) < ?5"
            }
            "week" => "a.deleted_at IS NULL AND COALESCE(a.taken_at, a.mtime) >= ?1",
            "month" => "a.deleted_at IS NULL AND COALESCE(a.taken_at, a.mtime) >= ?1",
            "year" => "a.deleted_at IS NULL AND COALESCE(a.taken_at, a.mtime) >= ?1",
            "videos" => "a.deleted_at IS NULL AND a.media_type = 'video'",
            "largevideos" => "a.deleted_at IS NULL AND a.media_type = 'video' AND a.file_size >= ?1",
            "screenshots" => "a.deleted_at IS NULL AND (a.media_subtypes & 2) != 0",
            "recordings" => "a.deleted_at IS NULL AND (a.media_subtypes & 32) != 0",
            "livephotos" => "a.deleted_at IS NULL AND (a.media_subtypes & 1) != 0",
            "duplicates" => {
                "a.deleted_at IS NULL AND a.id IN (SELECT asset_id FROM asset_groups WHERE group_type IN ('exact', 'cloud_dup') AND is_recommended = 0)"
            }
            "utility" => "a.deleted_at IS NULL AND COALESCE(an.is_utility, 0) = 1",
            _ => "a.deleted_at IS NULL",
        };

        let order_clause = match category {
            "random" => "ORDER BY RANDOM()",
            "videos" | "largevideos" => "ORDER BY a.file_size DESC",
            _ => "ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC",
        };

        let sql = format!(
            "SELECT a.id, a.source_type, a.external_id, a.filename, a.format_ext,
                    a.media_type, a.is_cloud_only, a.file_size, a.duration,
                    COALESCE(a.taken_at, a.mtime), a.width, a.height,
                    a.media_subtypes, a.scan_stage, a.reviewed,
                    an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                    an.utility_category, an.utility_reason, an.ocr_summary
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE {where_clause}
             {order_clause}
             LIMIT ?2 OFFSET ?3"
        );

        let filter_param: i64 = match category {
            "week" => week_ago,
            "month" => month_ago,
            "year" => year_ago,
            "largevideos" => large_bytes,
            _ => 0,
        };

        self.with_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = if category == "onthisday" {
                stmt.query_map(
                    params![filter_param, limit_i64, offset_i64, today_md, current_year],
                    map_asset_row,
                )?
                .collect::<Result<Vec<_>, _>>()?
            } else {
                stmt.query_map(params![filter_param, limit_i64, offset_i64], map_asset_row)?
                    .collect::<Result<Vec<_>, _>>()?
            };
            Ok(rows)
        })
    }

    pub fn query_asset_groups(
        &self,
        group_type_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AssetGroupDto>, String> {
        self.with_conn(|conn| {
            let group_ids: Vec<(i64, String)> = if let Some(gt) = group_type_filter {
                let mut s = conn.prepare(
                    "SELECT DISTINCT g.group_id, g.group_type
                     FROM asset_groups g
                     JOIN assets a ON a.id = g.asset_id
                     WHERE a.deleted_at IS NULL AND g.group_type = ?1
                     ORDER BY g.group_id ASC
                     LIMIT ?2",
                )?;
                let res = s
                    .query_map(params![gt, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<Vec<_>, _>>()?;
                res
            } else {
                let mut s = conn.prepare(
                    "SELECT DISTINCT g.group_id, g.group_type
                     FROM asset_groups g
                     JOIN assets a ON a.id = g.asset_id
                     WHERE a.deleted_at IS NULL
                     ORDER BY g.group_id ASC
                     LIMIT ?1",
                )?;
                let res = s
                    .query_map(params![limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<Vec<_>, _>>()?;
                res
            };

            let mut result = Vec::with_capacity(group_ids.len());
            let mut member_stmt = conn.prepare(
                "SELECT a.id, a.source_type, a.external_id, a.filename, a.format_ext,
                        a.media_type, a.is_cloud_only, a.file_size, a.duration,
                        COALESCE(a.taken_at, a.mtime), a.width, a.height,
                        a.media_subtypes, a.scan_stage, a.reviewed,
                        an.aesthetic_score, an.blur_score, COALESCE(an.is_utility, 0),
                        an.utility_category, an.utility_reason, an.ocr_summary,
                        g.best_score, g.is_recommended, g.reason_tags
                 FROM asset_groups g
                 JOIN assets a ON a.id = g.asset_id
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE g.group_id = ?1 AND a.deleted_at IS NULL
                 ORDER BY g.is_recommended DESC, g.best_score DESC, a.file_size DESC",
            )?;

            for (group_id, group_type) in group_ids {
                let members = member_stmt
                    .query_map(params![group_id], |row| {
                        let asset = map_asset_row(row)?;
                        let best_score: f32 = row.get(21)?;
                        let is_recommended = row.get::<_, i32>(22)? != 0;
                        let tags_raw: String = row.get(23)?;
                        let reason_tags: Vec<String> =
                            serde_json::from_str(&tags_raw).unwrap_or_default();
                        Ok(GroupMemberDto {
                            asset,
                            best_score,
                            is_recommended,
                            reason_tags,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;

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
                    "INSERT INTO cleanup_logs (asset_id, external_id, source_type, file_size, is_cloud_only, category, cleaned_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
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

fn map_asset_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaAssetDto> {
    let id: i64 = row.get(0)?;
    Ok(MediaAssetDto {
        id,
        source_type: row.get(1)?,
        external_id: row.get(2)?,
        filename: row.get(3)?,
        format_ext: row.get(4)?,
        media_type: row.get(5)?,
        is_cloud_only: row.get::<_, i32>(6)? != 0,
        file_size: row.get(7)?,
        duration: row.get(8)?,
        taken_at: row.get(9)?,
        width: row.get(10)?,
        height: row.get(11)?,
        media_subtypes: row.get::<_, i64>(12)? as u32,
        scan_stage: row.get(13)?,
        reviewed: row.get::<_, i32>(14)? != 0,
        aesthetic_score: row.get(15)?,
        blur_score: row.get(16)?,
        is_utility: row.get::<_, i32>(17)? != 0,
        utility_category: row.get(18)?,
        utility_reason: row.get(19)?,
        ocr_summary: row.get(20)?,
        thumb_url: format!("thumb://localhost/{id}"),
    })
}
