use crate::ffi::swift_bridge::{self, BridgeCapabilities};
use crate::state::{write_thumb_cache_marker, AppState};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub scan_unreviewed_only: bool,
    pub large_video_threshold_mb: i64,
    pub safe_delete_to_trash: bool,
    pub similarity_level: String, // "strict" | "standard" | "loose"
    pub enable_vision_ai: bool,
}

impl Default for AppSettingsDto {
    fn default() -> Self {
        Self {
            scan_unreviewed_only: true,
            large_video_threshold_mb: 300,
            safe_delete_to_trash: true,
            similarity_level: "standard".into(),
            enable_vision_ai: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCapabilitiesDto {
    pub bridge: BridgeCapabilities,
    pub thumb_cache_dir: String,
    pub arch: String,
    pub os: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbCacheStatsDto {
    pub file_count: usize,
    pub total_bytes: u64,
}

const SETTINGS_KEY: &str = "app_settings_v1";

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettingsDto, String> {
    match state.db.get_setting(SETTINGS_KEY)? {
        Some(json) => Ok(serde_json::from_str(&json).unwrap_or_default()),
        None => Ok(AppSettingsDto::default()),
    }
}

#[tauri::command]
pub fn save_app_settings(
    state: State<'_, AppState>,
    settings: AppSettingsDto,
) -> Result<AppSettingsDto, String> {
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.db.set_setting(SETTINGS_KEY, &json)?;
    Ok(settings)
}

#[tauri::command]
pub fn get_system_capabilities(state: State<'_, AppState>) -> Result<SystemCapabilitiesDto, String> {
    let bridge = swift_bridge::get_bridge_capabilities().unwrap_or(BridgeCapabilities {
        bridge_version: "unavailable".into(),
        os_version: std::env::consts::OS.into(),
        supports_aesthetics_v15: false,
        supports_foundation_models: false,
        photo_kit_auth_status: -1,
    });

    Ok(SystemCapabilitiesDto {
        bridge,
        thumb_cache_dir: state.thumb_cache_dir.to_string_lossy().into_owned(),
        arch: std::env::consts::ARCH.into(),
        os: std::env::consts::OS.into(),
    })
}

fn sum_jpg_dir_stats(dir: &Path) -> (usize, u64) {
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jpg") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    file_count += 1;
                    total_bytes += meta.len();
                }
            }
        }
    }
    (file_count, total_bytes)
}

#[tauri::command]
pub fn get_thumb_cache_stats(state: State<'_, AppState>) -> Result<ThumbCacheStatsDto, String> {
    let (base_count, base_bytes) = sum_jpg_dir_stats(&state.thumb_cache_dir);
    let (hd_count, hd_bytes) = sum_jpg_dir_stats(&state.thumb_cache_dir.join("hd"));
    Ok(ThumbCacheStatsDto {
        file_count: base_count + hd_count,
        total_bytes: base_bytes + hd_bytes,
    })
}

#[tauri::command]
pub fn clear_thumb_cache(state: State<'_, AppState>) -> Result<ThumbCacheStatsDto, String> {
    if state.thumb_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&state.thumb_cache_dir);
    }
    let _ = std::fs::create_dir_all(&state.thumb_cache_dir);
    write_thumb_cache_marker(&state.thumb_cache_dir);
    Ok(ThumbCacheStatsDto {
        file_count: 0,
        total_bytes: 0,
    })
}

#[tauri::command]
pub fn reset_library_index(state: State<'_, AppState>) -> Result<(), String> {
    let _task = state.begin_task()?;
    if state.current_progress().is_running {
        return Err("请等待当前扫描结束后再重置索引".into());
    }
    state.db.reset_library_index()?;
    crate::engine::semantic::clear_index(&state)?;
    if state.thumb_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&state.thumb_cache_dir);
    }
    let _ = std::fs::create_dir_all(&state.thumb_cache_dir);
    write_thumb_cache_marker(&state.thumb_cache_dir);
    Ok(())
}
