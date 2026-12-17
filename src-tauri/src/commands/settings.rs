use crate::ffi::swift_bridge::{self, BridgeCapabilities};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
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

#[tauri::command]
pub fn get_thumb_cache_stats(state: State<'_, AppState>) -> Result<ThumbCacheStatsDto, String> {
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(&state.thumb_cache_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    file_count += 1;
                    total_bytes += meta.len();
                }
            }
        }
    }
    Ok(ThumbCacheStatsDto {
        file_count,
        total_bytes,
    })
}

#[tauri::command]
pub fn clear_thumb_cache(state: State<'_, AppState>) -> Result<ThumbCacheStatsDto, String> {
    if state.thumb_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&state.thumb_cache_dir);
    }
    let _ = std::fs::create_dir_all(&state.thumb_cache_dir);
    Ok(ThumbCacheStatsDto {
        file_count: 0,
        total_bytes: 0,
    })
}

#[tauri::command]
pub fn reset_library_index(state: State<'_, AppState>) -> Result<(), String> {
    state.db.reset_library_index()?;
    if state.thumb_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&state.thumb_cache_dir);
    }
    let _ = std::fs::create_dir_all(&state.thumb_cache_dir);
    Ok(())
}
