use crate::db::repository::{
    AssetGroupDto, AssetPageDto, AssetQueryFilter, CleanupLogDto, CleanupResult, LibraryOverview,
    MediaAssetDto, SUBTYPE_LIVE_PHOTO,
};
use crate::engine::preference::{self, PreferenceModelStatsDto};
use crate::ffi::swift_bridge::{self, PhotoKitAlbumDto};
use crate::platform;
use crate::state::AppState;
use rusqlite::params;
use std::path::{Path, PathBuf};
use tauri::State;

#[tauri::command]
pub async fn get_library_overview(
    state: State<'_, AppState>,
    large_video_threshold_mb: Option<i64>,
) -> Result<LibraryOverview, String> {
    let state = state.inner().clone();
    let threshold = large_video_threshold_mb.unwrap_or(300);
    tauri::async_runtime::spawn_blocking(move || state.db.get_library_overview(threshold))
        .await
        .map_err(|e| format!("overview task failed: {e}"))?
}

#[tauri::command]
pub async fn get_category_assets(
    state: State<'_, AppState>,
    category: String,
    limit: Option<usize>,
    offset: Option<usize>,
    large_video_threshold_mb: Option<i64>,
    only_unreviewed: Option<bool>,
) -> Result<Vec<MediaAssetDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.db.query_category_assets(
            &category,
            limit.unwrap_or(100),
            offset.unwrap_or(0),
            large_video_threshold_mb.unwrap_or(300),
            only_unreviewed.unwrap_or(true),
        )
    })
    .await
    .map_err(|e| format!("category query failed: {e}"))?
}

#[tauri::command]
pub async fn query_assets(
    state: State<'_, AppState>,
    filter: AssetQueryFilter,
) -> Result<AssetPageDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.db.query_assets_page(&filter))
        .await
        .map_err(|e| format!("query assets failed: {e}"))?
}

#[tauri::command]
pub async fn get_asset_groups(
    state: State<'_, AppState>,
    group_type: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<AssetGroupDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.db.query_asset_groups_page(
            group_type.as_deref(),
            limit.unwrap_or(80),
            offset.unwrap_or(0),
        )
    })
    .await
    .map_err(|e| format!("query groups failed: {e}"))?
}

/// 统一安全删除入口（红线：绝不静默永久删除；本地文件移入 macOS 废纸篓，PhotoKit 移入“最近删除”保留 30 天）
#[tauri::command]
pub async fn cleanup_assets(
    state: State<'_, AppState>,
    asset_ids: Vec<i64>,
    category: String,
) -> Result<CleanupResult, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        if asset_ids.is_empty() {
            return Ok(CleanupResult {
                deleted_count: 0,
                freed_local_bytes: 0,
                freed_cloud_bytes: 0,
                failed_ids: Vec::new(),
                cancelled: false,
            });
        }

        let targets: Vec<(i64, String, String, i64, bool)> = state.db.with_conn(|conn| {
            let mut out = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, external_id, source_type, file_size, is_cloud_only
                 FROM assets WHERE id = ?1 AND deleted_at IS NULL",
            )?;
            for id in &asset_ids {
                if let Ok(row) = stmt.query_row(params![id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i32>(4)? != 0,
                    ))
                }) {
                    out.push(row);
                }
            }
            Ok(out)
        })?;

        let mut succeeded: Vec<(i64, String, String, i64, bool)> = Vec::new();
        let mut failed_ids: Vec<i64> = Vec::new();
        let mut photokit_batch: Vec<(i64, String, String, i64, bool)> = Vec::new();

        for entry in targets {
            if entry.2 == "photokit" {
                photokit_batch.push(entry);
            } else {
                // 本地文件移入系统废纸篓 / Windows 回收站
                match platform::move_to_trash(Path::new(&entry.1)) {
                    Ok(_) => succeeded.push(entry),
                    Err(_) => failed_ids.push(entry.0),
                }
            }
        }

        let mut cancelled = false;
        if !photokit_batch.is_empty() {
            let local_ids: Vec<String> = photokit_batch.iter().map(|e| e.1.clone()).collect();
            match swift_bridge::delete_photokit_assets(&local_ids) {
                Ok(_) => succeeded.extend(photokit_batch),
                Err(err) => {
                    if err == "USER_CANCELLED" {
                        cancelled = true;
                    }
                    failed_ids.extend(photokit_batch.into_iter().map(|e| e.0));
                }
            }
        }

        let mut freed_local_bytes = 0i64;
        let mut freed_cloud_bytes = 0i64;
        for entry in &succeeded {
            if entry.4 {
                freed_cloud_bytes += entry.3;
            } else {
                freed_local_bytes += entry.3;
            }
        }

        if !succeeded.is_empty() {
            // 必须在 mark_assets_deleted 触发删除向量前抓取特征与向量快照
            let succeeded_ids: Vec<i64> = succeeded.iter().map(|e| e.0).collect();
            if let Err(err) =
                preference::record_feedback(&state.db, &succeeded_ids, "delete", &category)
            {
                tracing::warn!(%err, "记录清理偏好反馈失败");
            }
            state.db.mark_assets_deleted(&succeeded, &category)?;
            super::storage::schedule(&state, true);
        }

        Ok(CleanupResult {
            deleted_count: succeeded.len(),
            freed_local_bytes,
            freed_cloud_bytes,
            failed_ids,
            cancelled,
        })
    })
    .await
    .map_err(|e| format!("cleanup task failed: {e}"))?
}

/// Live Photo 转静态图瘦身：保留静态照片，将本地配对的 `.mov` 短视频移入 macOS 废纸篓。
#[tauri::command]
pub async fn slim_live_photos(
    state: State<'_, AppState>,
    asset_ids: Vec<i64>,
) -> Result<CleanupResult, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        if asset_ids.is_empty() {
            return Ok(CleanupResult {
                deleted_count: 0,
                freed_local_bytes: 0,
                freed_cloud_bytes: 0,
                failed_ids: Vec::new(),
                cancelled: false,
            });
        }

        let targets: Vec<(i64, String, String, u32)> = state.db.with_conn(|conn| {
            let mut out = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT id, source_type, external_id, media_subtypes
                 FROM assets WHERE id = ?1 AND deleted_at IS NULL",
            )?;
            for id in &asset_ids {
                if let Ok(row) = stmt.query_row(params![id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)? as u32,
                    ))
                }) {
                    out.push(row);
                }
            }
            Ok(out)
        })?;

        let mut slimmed = 0usize;
        let mut freed_bytes = 0i64;
        let mut failed_ids = Vec::new();

        for (id, source_type, ext_id, subtypes) in targets {
            if source_type != "local" || (subtypes & SUBTYPE_LIVE_PHOTO == 0) {
                failed_ids.push(id);
                continue;
            }
            let img_path = Path::new(&ext_id);
            let Some(mov_path) = find_paired_mov_file(img_path) else {
                failed_ids.push(id);
                continue;
            };
            let mov_size = std::fs::metadata(&mov_path).map(|m| m.len() as i64).unwrap_or(0);
            if platform::move_to_trash(&mov_path).is_ok() {
                let mov_str = mov_path.to_string_lossy().into_owned();
                let _ = state.db.mark_live_photo_slimmed(id, &mov_str, mov_size);
                slimmed += 1;
                freed_bytes += mov_size;
            } else {
                failed_ids.push(id);
            }
        }

        Ok(CleanupResult {
            deleted_count: slimmed,
            freed_local_bytes: freed_bytes,
            freed_cloud_bytes: 0,
            failed_ids,
            cancelled: false,
        })
    })
    .await
    .map_err(|e| format!("slim live photos failed: {e}"))?
}

fn find_paired_mov_file(img_path: &Path) -> Option<PathBuf> {
    let parent = img_path.parent()?;
    let raw_stem = img_path.file_stem()?.to_string_lossy();
    // 优先按原始大小写直探，避免区分大小写文件系统上退化为整目录扫描
    for ext in ["MOV", "mov", "Mov"] {
        let candidate = parent.join(format!("{raw_stem}.{ext}"));
        if candidate.exists() {
            return Some(candidate);
        }
    }
    let stem = raw_stem.to_ascii_lowercase();
    if stem != raw_stem.as_ref() {
        for ext in ["mov", "MOV", "Mov"] {
            let candidate = parent.join(format!("{stem}.{ext}"));
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(parent) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let (Some(s), Some(e)) = (
                p.file_stem().and_then(|v| v.to_str()),
                p.extension().and_then(|v| v.to_str()),
            ) {
                if e.eq_ignore_ascii_case("mov") && s.to_ascii_lowercase() == stem {
                    return Some(p);
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn mark_asset_reviewed(
    state: State<'_, AppState>,
    asset_id: i64,
    reviewed: bool,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        if reviewed {
            if let Err(err) = preference::record_feedback(&state.db, &[asset_id], "keep", "swipe") {
                tracing::warn!(%err, "记录保留偏好反馈失败");
            }
        }
        state.db.mark_assets_reviewed(&[asset_id], reviewed)?;
        Ok(())
    })
    .await
    .map_err(|e| format!("mark reviewed failed: {e}"))?
}

#[tauri::command]
pub async fn mark_assets_reviewed(
    state: State<'_, AppState>,
    asset_ids: Vec<i64>,
    reviewed: bool,
) -> Result<usize, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        if reviewed && !asset_ids.is_empty() {
            if let Err(err) = preference::record_feedback(&state.db, &asset_ids, "keep", "swipe") {
                tracing::warn!(%err, "记录批量保留偏好反馈失败");
            }
        }
        state.db.mark_assets_reviewed(&asset_ids, reviewed)
    })
    .await
    .map_err(|e| format!("mark batch reviewed failed: {e}"))?
}

#[tauri::command]
pub async fn get_smart_swipe_deck(
    state: State<'_, AppState>,
    limit: Option<usize>,
    content_tags: Option<Vec<String>>,
) -> Result<Vec<MediaAssetDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        preference::build_smart_swipe_deck(&state.db, limit.unwrap_or(20), content_tags.as_deref())
    })
    .await
    .map_err(|e| format!("smart swipe deck failed: {e}"))?
}

#[tauri::command]
pub async fn set_asset_locked(
    state: State<'_, AppState>,
    asset_id: i64,
    locked: bool,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        state.db.set_asset_locked(asset_id, locked)
    })
    .await
    .map_err(|e| format!("set locked failed: {e}"))?
}

#[tauri::command]
pub async fn get_preference_model_stats(
    state: State<'_, AppState>,
) -> Result<PreferenceModelStatsDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || preference::get_stats(&state.db))
        .await
        .map_err(|e| format!("preference stats failed: {e}"))?
}

#[tauri::command]
pub async fn reset_preference_model(state: State<'_, AppState>) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = state.begin_task()?;
        preference::reset_model(&state.db)
    })
    .await
    .map_err(|e| format!("reset preference failed: {e}"))?
}

#[tauri::command]
pub fn reveal_in_finder(path: String) -> Result<(), String> {
    platform::reveal_in_file_manager(&path)
}

#[tauri::command]
pub async fn get_cleanup_logs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<CleanupLogDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.db.list_cleanup_logs(limit.unwrap_or(20)))
        .await
        .map_err(|e| format!("cleanup logs failed: {e}"))?
}

#[tauri::command]
pub async fn get_photokit_albums(
    state: State<'_, AppState>,
) -> Result<Vec<PhotoKitAlbumDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut albums = swift_bridge::enumerate_photokit_albums()?;
        // 共用一次批量查询，封面不可用时仍返回相册列表。
        let ids: Vec<_> = albums
            .iter()
            .flat_map(|a| a.cover_ids.iter().cloned())
            .collect();
        match state.db.query_assets_by_external_ids("photokit", &ids, ids.len()) {
            Ok(assets) => {
                let urls: std::collections::HashMap<_, _> = assets
                    .into_iter()
                    .map(|asset| (asset.external_id, asset.thumb_url))
                    .collect();
                for album in &mut albums {
                    album.cover_urls = album
                        .cover_ids
                        .iter()
                        .filter_map(|id| urls.get(id).cloned())
                        .collect();
                }
            }
            Err(err) => tracing::warn!(%err, "相册封面读取失败"),
        }
        Ok(albums)
    })
    .await
    .map_err(|e| format!("photokit albums failed: {e}"))?
}

#[tauri::command]
pub async fn get_photokit_album_assets(
    state: State<'_, AppState>,
    album_local_id: String,
    limit: Option<usize>,
) -> Result<Vec<MediaAssetDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let asset_ids = swift_bridge::enumerate_photokit_album_asset_ids(&album_local_id)?;
        state
            .db
            .query_assets_by_external_ids("photokit", &asset_ids, limit.unwrap_or(500))
    })
    .await
    .map_err(|e| format!("photokit album assets failed: {e}"))?
}

#[tauri::command(async)]
pub fn preview_album_deletion(album_local_id: String) -> Result<Vec<String>, String> {
    swift_bridge::enumerate_photokit_album_asset_ids(&album_local_id)
}

#[tauri::command(async)]
pub fn delete_photokit_album(
    state: State<'_, AppState>,
    album_local_id: String,
    title: String,
    asset_ids: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let _task = state.begin_task()?;
    let ids = asset_ids.as_deref().unwrap_or_default();
    let indexed = state.db.query_assets_by_external_ids("photokit", ids, ids.len())?;
    swift_bridge::delete_photokit_album(&album_local_id, &title, asset_ids.as_deref())?;

    if !indexed.is_empty() {
        let entries: Vec<_> = indexed
            .into_iter()
            .map(|a| (a.id, a.external_id, a.source_type, a.file_size, a.is_cloud_only))
            .collect();
        // 整相册删除属于集合级操作，暂不计入单图清理偏好模型
        if let Err(err) = state.db.mark_assets_deleted(&entries, "album") {
            tracing::error!(%err, "相册删除后更新索引失败");
            return Ok(Some("系统已删除相册及内容，本地索引更新失败，请重新扫描".into()));
        }
    }
    Ok(None)
}
