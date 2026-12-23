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
    #[serde(default)]
    pub original_policy: OriginalPolicy,
    #[serde(default)]
    pub studio_cache_mb: u32,
    #[serde(default)]
    pub studio_days: u32,
    #[serde(default = "default_app_icon")]
    pub app_icon: String,
    #[serde(default = "default_app_icon_backdrop")]
    pub app_icon_backdrop: String,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum OriginalPolicy {
    #[default]
    Manual,
    Zoom,
    View,
    Offline,
}

pub const DEFAULT_APP_ICON: &str = "polaroid-mist";
pub const DEFAULT_APP_ICON_BACKDROP: &str = "apricot";

fn default_app_icon() -> String {
    DEFAULT_APP_ICON.into()
}

fn default_app_icon_backdrop() -> String {
    DEFAULT_APP_ICON_BACKDROP.into()
}

pub fn normalize_app_icon(key: &str) -> &'static str {
    match key {
        "polaroid-mist" => "polaroid-mist",
        "polaroid-ivory" => "polaroid-ivory",
        "polaroid-gold" => "polaroid-gold",
        "viewfinder-paper" => "viewfinder-paper",
        _ => DEFAULT_APP_ICON,
    }
}

pub fn normalize_app_icon_backdrop(key: &str) -> &'static str {
    match key {
        "apricot" => "apricot",
        "cerulean" => "cerulean",
        "rose" => "rose",
        "celadon" => "celadon",
        "buttercream" => "buttercream",
        "lavender" => "lavender",
        "porcelain" => "porcelain",
        "sunset" => "sunset",
        _ => DEFAULT_APP_ICON_BACKDROP,
    }
}

const SLEEK_CAT_03_SVG: &str = r##"<path d="M36 78 C36.5 64 38.5 55 41.5 41.5 C42.2 38.2 46 37.3 48.4 39.8 L54.2 46 C58 45 62 45 65.8 46 L71.6 39.8 C74 37.3 77.8 38.2 78.5 41.5 C81.5 55 83.5 64 84 78 Z" fill="#11100E" /><path d="M39 78 C39.5 65 41 56.5 43.2 45 L51 50.5 C56.5 48.8 63.5 48.8 69 50.5 L76.8 45 C79 56.5 80.5 65 81 78 Z" fill="#1B1A16" /><circle cx="51" cy="60.5" r="5.3" fill="#D0F03A" /><circle cx="51.2" cy="60.5" r="3.1" fill="#11100E" /><circle cx="49.7" cy="58.8" r="1.35" fill="#FFFFFF" /><circle cx="69" cy="60.5" r="5.3" fill="#D0F03A" /><circle cx="68.8" cy="60.5" r="3.1" fill="#11100E" /><circle cx="67.3" cy="58.8" r="1.35" fill="#FFFFFF" />"##;

fn backdrop_gradient_stops(backdrop: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match normalize_app_icon_backdrop(backdrop) {
        "cerulean" => (
            r##"<stop offset="0%" stop-color="#7AAEC8" /><stop offset="100%" stop-color="#5285A6" />"##,
            "#1F4157",
            "",
            "",
        ),
        "rose" => (
            r##"<stop offset="0%" stop-color="#DF9A92" /><stop offset="100%" stop-color="#BE716A" />"##,
            "#5E2B27",
            "",
            "",
        ),
        "celadon" => (
            r##"<stop offset="0%" stop-color="#6EAFA7" /><stop offset="100%" stop-color="#498A84" />"##,
            "#1B4541",
            "",
            "",
        ),
        "buttercream" => (
            r##"<stop offset="0%" stop-color="#F2DA8A" /><stop offset="100%" stop-color="#E0BE58" />"##,
            "#6E5616",
            "",
            "",
        ),
        "lavender" => (
            r##"<stop offset="0%" stop-color="#9B95C4" /><stop offset="100%" stop-color="#766FA3" />"##,
            "#312C54",
            "",
            "",
        ),
        "porcelain" => (
            r##"<stop offset="0%" stop-color="#FDFBF6" /><stop offset="100%" stop-color="#ECE4D3" />"##,
            "#736853",
            r##"stroke="#D6CCB6" stroke-width="2.5""##,
            r##"stroke="#DDD4C0" stroke-width="1.2""##,
        ),
        "sunset" => (
            r##"<stop offset="0%" stop-color="#EBA684" /><stop offset="52%" stop-color="#D47F7E" /><stop offset="100%" stop-color="#7382A8" />"##,
            "#3B2838",
            "",
            "",
        ),
        _ => (
            r##"<stop offset="0%" stop-color="#F0B98C" /><stop offset="100%" stop-color="#D98C62" />"##,
            "#6E381C",
            "",
            "",
        ),
    }
}

fn build_app_icon_svg(icon_key: &str, backdrop_key: &str) -> String {
    let inner = match normalize_app_icon(icon_key) {
        "viewfinder-paper" => format!(
            r##"<defs><linearGradient id="paper" x1="16" y1="8" x2="104" y2="112" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#FCF9F2" /><stop offset="100%" stop-color="#ECE3CE" /></linearGradient><linearGradient id="gold" x1="20" y1="20" x2="100" y2="100" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#CCA650" /><stop offset="100%" stop-color="#A68232" /></linearGradient></defs><rect x="4" y="4" width="112" height="112" rx="26" fill="url(#paper)" stroke="#D8CEB8" stroke-width="3" /><g stroke="url(#gold)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" fill="none"><path d="M22 36 V25 C22 23.3 23.3 22 25 22 H36" /><path d="M84 22 H95 C96.7 22 98 23.3 98 25 V36" /><path d="M22 84 V95 C22 96.7 23.3 98 25 98 H36" /><path d="M84 98 H95 C96.7 98 98 96.7 98 95 V84" /></g><path d="M56 22 H64" stroke="#B69344" stroke-width="1.8" stroke-linecap="round" opacity="0.65" /><circle cx="88" cy="32" r="3.6" fill="#A95140" /><path d="M27 87 H93" stroke="#C7B99D" stroke-width="2" stroke-linecap="round" /><g transform="translate(60, 87) scale(1.14) translate(-60, -78)">{SLEEK_CAT_03_SVG}</g>"##
        ),
        normalized => {
            let (win_top, win_bot, sun) = match normalized {
                "polaroid-ivory" => (
                    "#F8F2E4",
                    "#EAE0C9",
                    r##"<circle cx="77" cy="35" r="5" fill="#DFB85A" />"##,
                ),
                "polaroid-gold" => (
                    "#FCF1CB",
                    "#ECC76B",
                    r##"<circle cx="77" cy="35" r="6" fill="#FFFDF5" opacity="0.72" />"##,
                ),
                _ => (
                    "#EAF2F6",
                    "#C6DCE6",
                    r##"<circle cx="77" cy="35" r="5" fill="#E6C367" />"##,
                ),
            };
            let (stops, shadow, outer_stroke, card_stroke) = backdrop_gradient_stops(backdrop_key);
            format!(
                r##"<defs><linearGradient id="bg" x1="12" y1="8" x2="108" y2="112" gradientUnits="userSpaceOnUse">{stops}</linearGradient><linearGradient id="win" x1="29" y1="25" x2="91" y2="78" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="{win_top}" /><stop offset="100%" stop-color="{win_bot}" /></linearGradient><filter id="shadow" x="-15%" y="-15%" width="130%" height="130%"><feDropShadow dx="0" dy="4" stdDeviation="4" flood-color="{shadow}" flood-opacity="0.26" /></filter><clipPath id="clip"><rect x="29" y="25" width="62" height="53" rx="5" /></clipPath></defs><rect x="4" y="4" width="112" height="112" rx="26" fill="url(#bg)" {outer_stroke} /><g filter="url(#shadow)"><rect x="23" y="19" width="74" height="82" rx="9" fill="#FCF9F2" {card_stroke} /></g><rect x="29" y="25" width="62" height="53" rx="5" fill="{win_bot}" /><g clip-path="url(#clip)"><rect x="29" y="25" width="62" height="53" fill="url(#win)" />{sun}{SLEEK_CAT_03_SVG}</g><rect x="31" y="87" width="24" height="3.2" rx="1.6" fill="#D8CEB8" /><circle cx="85" cy="88.6" r="2.6" fill="#D6B86C" />"##
            )
        }
    };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024" fill="none"><svg x="32" y="32" width="960" height="960" viewBox="0 0 120 120" fill="none">{inner}</svg></svg>"#
    )
}

pub fn apply_app_icon(icon_key: &str, backdrop_key: &str) {
    let svg = build_app_icon_svg(icon_key, backdrop_key);
    if let Err(err) = swift_bridge::set_app_icon_svg(svg.as_bytes()) {
        tracing::warn!("设置 macOS 程序坞图标失败: {err}");
    }
}

impl Default for AppSettingsDto {
    fn default() -> Self {
        Self {
            scan_unreviewed_only: true,
            large_video_threshold_mb: 300,
            safe_delete_to_trash: true,
            similarity_level: "standard".into(),
            enable_vision_ai: false,
            original_policy: OriginalPolicy::Manual,
            studio_cache_mb: 1024,
            studio_days: 7,
            app_icon: default_app_icon(),
            app_icon_backdrop: default_app_icon_backdrop(),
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
    let mut dto: AppSettingsDto = match state.db.get_setting(SETTINGS_KEY)? {
        Some(json) => serde_json::from_str(&json).unwrap_or_default(),
        None => AppSettingsDto::default(),
    };
    dto.app_icon = normalize_app_icon(&dto.app_icon).into();
    dto.app_icon_backdrop = normalize_app_icon_backdrop(&dto.app_icon_backdrop).into();
    Ok(dto)
}

#[tauri::command]
pub fn save_app_settings(
    state: State<'_, AppState>,
    mut settings: AppSettingsDto,
) -> Result<AppSettingsDto, String> {
    settings.app_icon = normalize_app_icon(&settings.app_icon).into();
    settings.app_icon_backdrop = normalize_app_icon_backdrop(&settings.app_icon_backdrop).into();
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.db.set_setting(SETTINGS_KEY, &json)?;
    crate::protocol::thumb::set_offline(settings.original_policy == OriginalPolicy::Offline);
    apply_app_icon(&settings.app_icon, &settings.app_icon_backdrop);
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
    let _studio = super::studio::exclusive()?;
    super::studio::clear_cache(&state)?;
    state.db.reset_library_index()?;
    crate::engine::semantic::clear_index(&state)?;
    if state.thumb_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&state.thumb_cache_dir);
    }
    let _ = std::fs::create_dir_all(&state.thumb_cache_dir);
    write_thumb_cache_marker(&state.thumb_cache_dir);
    Ok(())
}
