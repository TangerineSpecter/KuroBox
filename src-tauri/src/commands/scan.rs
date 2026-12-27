use crate::db::repository::ScanSourceDto;
use crate::ffi::swift_bridge;
use crate::pipeline::stages::run_clustering_and_scoring;
use crate::pipeline::{spawn_scan_pipeline, spawn_vision_scoring_task, EVENT_SCAN_COMPLETED};
use crate::scanner::local::LocalDirectorySource;
use crate::scanner::photokit::PhotoKitSource;
use crate::scanner::MediaSource;
use crate::state::{AppState, ScanProgress};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn start_local_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    enable_vision_ai: Option<bool>,
    similarity_level: Option<String>,
) -> Result<ScanProgress, String> {
    let source: Box<dyn MediaSource> = Box::new(LocalDirectorySource::new(PathBuf::from(path)));
    spawn_scan_pipeline(
        app,
        state.inner().clone(),
        vec![source],
        enable_vision_ai.unwrap_or(false),
        similarity_level.unwrap_or_else(|| "standard".into()),
    )?;
    Ok(state.current_progress())
}

#[tauri::command]
pub fn start_photokit_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    limit: Option<u32>,
    enable_vision_ai: Option<bool>,
    similarity_level: Option<String>,
) -> Result<ScanProgress, String> {
    let source: Box<dyn MediaSource> = Box::new(PhotoKitSource::new(limit.unwrap_or(0)));
    spawn_scan_pipeline(
        app,
        state.inner().clone(),
        vec![source],
        enable_vision_ai.unwrap_or(false),
        similarity_level.unwrap_or_else(|| "standard".into()),
    )?;
    Ok(state.current_progress())
}

#[tauri::command]
pub fn rescan_all_sources(
    app: AppHandle,
    state: State<'_, AppState>,
    enable_vision_ai: Option<bool>,
    similarity_level: Option<String>,
) -> Result<ScanProgress, String> {
    let saved_sources = state.db.list_scan_sources()?;
    if saved_sources.is_empty() {
        return Err("尚未导入任何本地文件夹或系统相册".into());
    }

    let sources: Vec<Box<dyn MediaSource>> = saved_sources
        .into_iter()
        .map(|s| {
            if s.source_type == "photokit" {
                Box::new(PhotoKitSource::new(0)) as Box<dyn MediaSource>
            } else {
                Box::new(LocalDirectorySource::new(PathBuf::from(s.path_or_id)))
                    as Box<dyn MediaSource>
            }
        })
        .collect();

    spawn_scan_pipeline(
        app,
        state.inner().clone(),
        sources,
        enable_vision_ai.unwrap_or(false),
        similarity_level.unwrap_or_else(|| "standard".into()),
    )?;
    Ok(state.current_progress())
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) -> Result<(), String> {
    state.scan_cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub fn get_scan_progress(state: State<'_, AppState>) -> ScanProgress {
    state.current_progress()
}

#[tauri::command]
pub fn list_scan_sources(state: State<'_, AppState>) -> Result<Vec<ScanSourceDto>, String> {
    state.db.list_scan_sources()
}

#[tauri::command]
pub fn remove_scan_source(state: State<'_, AppState>, source_id: i64) -> Result<(), String> {
    let _task = state.begin_task()?;
    state.db.remove_scan_source(source_id)?;
    super::storage::schedule(&state,true);
    Ok(())
}

#[tauri::command]
pub fn request_photokit_permission() -> i32 {
    swift_bridge::request_photokit_auth()
}

#[tauri::command]
pub async fn recluster_groups(
    app: AppHandle,
    state: State<'_, AppState>,
    similarity_level: String,
) -> Result<usize, String> {
    let task = state.begin_task()?;
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _task = task;
        let (groups_count, dup_count) =
            run_clustering_and_scoring(&app_state, &similarity_level)?;
        let progress = app_state.update_progress(|p| {
            p.similar_groups_found = groups_count;
            p.duplicates_found = dup_count;
        });
        let _ = app.emit(EVENT_SCAN_COMPLETED, &progress);
        Ok(groups_count)
    })
    .await
    .map_err(|e| format!("recluster failed: {e}"))?
}

#[tauri::command]
pub fn start_vision_scoring(
    app: AppHandle,
    state: State<'_, AppState>,
    max_count: Option<usize>,
    similarity_level: Option<String>,
) -> Result<ScanProgress, String> {
    spawn_vision_scoring_task(
        app,
        state.inner().clone(),
        max_count.unwrap_or(0),
        similarity_level.unwrap_or_else(|| "standard".into()),
    )
}
