use crate::db::repository::{AssetGroupDto, CleanupResult, LibraryOverview, MediaAssetDto};
use crate::ffi::swift_bridge;
use crate::state::AppState;
use rusqlite::params;
use tauri::State;

#[tauri::command]
pub fn get_library_overview(
    state: State<'_, AppState>,
    large_video_threshold_mb: Option<i64>,
) -> Result<LibraryOverview, String> {
    state
        .db
        .get_library_overview(large_video_threshold_mb.unwrap_or(300))
}

#[tauri::command]
pub fn get_category_assets(
    state: State<'_, AppState>,
    category: String,
    limit: Option<usize>,
    offset: Option<usize>,
    large_video_threshold_mb: Option<i64>,
) -> Result<Vec<MediaAssetDto>, String> {
    state.db.query_category_assets(
        &category,
        limit.unwrap_or(100),
        offset.unwrap_or(0),
        large_video_threshold_mb.unwrap_or(300),
    )
}

#[tauri::command]
pub fn get_asset_groups(
    state: State<'_, AppState>,
    group_type: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<AssetGroupDto>, String> {
    state
        .db
        .query_asset_groups(group_type.as_deref(), limit.unwrap_or(60))
}

/// 统一安全删除入口（红线：绝不静默永久删除；本地文件移入 macOS 废纸篓，PhotoKit 移入“最近删除”保留 30 天）
#[tauri::command]
pub fn cleanup_assets(
    state: State<'_, AppState>,
    asset_ids: Vec<i64>,
    category: String,
) -> Result<CleanupResult, String> {
    if asset_ids.is_empty() {
        return Ok(CleanupResult {
            deleted_count: 0,
            freed_local_bytes: 0,
            freed_cloud_bytes: 0,
            failed_ids: Vec::new(),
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
            // 本地文件使用 trash crate 移入 macOS 废纸篓
            match trash::delete(&entry.1) {
                Ok(_) => succeeded.push(entry),
                Err(_) => failed_ids.push(entry.0),
            }
        }
    }

    if !photokit_batch.is_empty() {
        let local_ids: Vec<String> = photokit_batch.iter().map(|e| e.1.clone()).collect();
        match swift_bridge::delete_photokit_assets(&local_ids) {
            Ok(_) => succeeded.extend(photokit_batch),
            Err(_) => failed_ids.extend(photokit_batch.into_iter().map(|e| e.0)),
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
        state.db.mark_assets_deleted(&succeeded, &category)?;
    }

    Ok(CleanupResult {
        deleted_count: succeeded.len(),
        freed_local_bytes,
        freed_cloud_bytes,
        failed_ids,
    })
}

#[tauri::command]
pub fn mark_asset_reviewed(
    state: State<'_, AppState>,
    asset_id: i64,
    reviewed: bool,
) -> Result<(), String> {
    state.db.with_conn(|conn| {
        conn.execute(
            "UPDATE assets SET reviewed = ?2 WHERE id = ?1",
            params![asset_id, i32::from(reviewed)],
        )?;
        Ok(())
    })
}
