use crate::db::repository::ScanSourceDto;
use crate::pipeline::spawn_scan_pipeline;
use crate::scanner::local::LocalDirectorySource;
use crate::scanner::photokit::PhotoKitSource;
use crate::state::{AppState, ScanProgress};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn start_local_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    enable_vision_ai: Option<bool>,
    similarity_level: Option<String>,
) -> Result<ScanProgress, String> {
    let source = Box::new(LocalDirectorySource::new(PathBuf::from(path)));
    spawn_scan_pipeline(
        app,
        state.inner().clone(),
        source,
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
    let source = Box::new(PhotoKitSource::new(limit.unwrap_or(5000)));
    spawn_scan_pipeline(
        app,
        state.inner().clone(),
        source,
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
