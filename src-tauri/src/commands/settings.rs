use crate::ffi::swift_bridge::BridgeCapabilities;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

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
    #[serde(default = "default_search_shortcut")]
    pub search_shortcut: String,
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
#[cfg(target_os = "windows")]
pub const DEFAULT_SEARCH_SHORTCUT: &str = "Ctrl+K";
#[cfg(not(target_os = "windows"))]
pub const DEFAULT_SEARCH_SHORTCUT: &str = "Meta+K";

fn default_app_icon() -> String {
    DEFAULT_APP_ICON.into()
}

fn default_app_icon_backdrop() -> String {
    DEFAULT_APP_ICON_BACKDROP.into()
}

fn default_search_shortcut() -> String {
    DEFAULT_SEARCH_SHORTCUT.into()
}

fn is_function_key(key: &str) -> bool {
    if let Some(rest) = key.strip_prefix('F') {
        if let Ok(num) = rest.parse::<u8>() {
            return (1..=12).contains(&num) && rest == num.to_string();
        }
    }
    false
}

fn normalize_shortcut_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("space") {
        return Some("Space".into());
    }
    if trimmed.len() == 1 {
        let ch = trimmed.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ch.is_ascii_digit()
            || matches!(ch, '/' | '-' | '=' | '`' | '[' | ']' | ';' | '\'' | ',' | '.')
        {
            return Some(ch.to_string());
        }
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if is_function_key(&upper) {
        return Some(upper);
    }
    None
}

/// 规范化搜索快捷键：空串表示禁用，非法组合回退默认快捷键。
pub fn normalize_search_shortcut(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let mut meta = false;
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut primary: Option<String> = None;

    for token in trimmed.split('+') {
        let part = token.trim();
        if part.is_empty() {
            return DEFAULT_SEARCH_SHORTCUT.into();
        }
        match part.to_ascii_lowercase().as_str() {
            "meta" | "cmd" | "command" | "super" => meta = true,
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            _ => {
                if primary.is_some() {
                    return DEFAULT_SEARCH_SHORTCUT.into();
                }
                let Some(norm_key) = normalize_shortcut_key(part) else {
                    return DEFAULT_SEARCH_SHORTCUT.into();
                };
                primary = Some(norm_key);
            }
        }
    }

    let Some(key) = primary else {
        return DEFAULT_SEARCH_SHORTCUT.into();
    };
    if !is_function_key(&key) && !meta && !ctrl && !alt {
        return DEFAULT_SEARCH_SHORTCUT.into();
    }

    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if meta {
        parts.push("Meta");
    }
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    parts.push(&key);
    parts.join("+")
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

pub fn apply_app_icon(app: Option<&AppHandle>, icon_key: &str, backdrop_key: &str) {
    let svg = build_app_icon_svg(icon_key, backdrop_key);
    if let Err(err) = crate::platform::set_app_icon_svg(app, svg.as_bytes()) {
        tracing::warn!("设置应用图标失败: {err}");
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
            search_shortcut: default_search_shortcut(),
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
    pub supports_system_photos: bool,
    pub supports_live_photo_slim: bool,
    pub supports_cloud_thumbnails: bool,
    pub supports_dynamic_icon: bool,
    pub ai_backend: String,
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
    dto.search_shortcut = normalize_search_shortcut(&dto.search_shortcut);
    Ok(dto)
}

#[tauri::command]
pub fn save_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettingsDto,
) -> Result<AppSettingsDto, String> {
    let _task = state.begin_task()?;
    settings.app_icon = normalize_app_icon(&settings.app_icon).into();
    settings.app_icon_backdrop = normalize_app_icon_backdrop(&settings.app_icon_backdrop).into();
    settings.search_shortcut = normalize_search_shortcut(&settings.search_shortcut);
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    state.db.set_setting(SETTINGS_KEY, &json)?;
    crate::protocol::thumb::set_offline(settings.original_policy == OriginalPolicy::Offline);
    apply_app_icon(Some(&app), &settings.app_icon, &settings.app_icon_backdrop);
    super::storage::schedule(&state, false);
    Ok(settings)
}

#[tauri::command]
pub fn get_system_capabilities(state: State<'_, AppState>) -> Result<SystemCapabilitiesDto, String> {
    let bridge = crate::platform::get_bridge_capabilities();
    let is_macos = cfg!(target_os = "macos");
    let ai_backend = crate::platform::ai_backend_name().to_string();

    Ok(SystemCapabilitiesDto {
        bridge,
        thumb_cache_dir: state.thumb_cache_dir.to_string_lossy().into_owned(),
        arch: std::env::consts::ARCH.into(),
        os: std::env::consts::OS.into(),
        supports_system_photos: is_macos,
        supports_live_photo_slim: is_macos,
        supports_cloud_thumbnails: is_macos,
        supports_dynamic_icon: is_macos || cfg!(target_os = "windows"),
        ai_backend,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_search_shortcut_handles_presets_disable_and_invalid_inputs() {
        assert_eq!(normalize_search_shortcut(""), "");
        assert_eq!(normalize_search_shortcut("   "), "");
        assert_eq!(normalize_search_shortcut("shift+meta+k"), "Meta+Shift+K");
        assert_eq!(normalize_search_shortcut("Alt+k"), "Alt+K");
        assert_eq!(normalize_search_shortcut("Meta+/"), "Meta+/");
        assert_eq!(normalize_search_shortcut("cmd+space"), "Meta+Space");
        assert_eq!(normalize_search_shortcut("f8"), "F8");
        assert_eq!(normalize_search_shortcut("k"), DEFAULT_SEARCH_SHORTCUT);
        assert_eq!(normalize_search_shortcut("Shift+K"), DEFAULT_SEARCH_SHORTCUT);
        assert_eq!(normalize_search_shortcut("Meta+"), DEFAULT_SEARCH_SHORTCUT);
        assert_eq!(
            normalize_search_shortcut("Meta+A+B"),
            DEFAULT_SEARCH_SHORTCUT
        );
        assert_eq!(
            normalize_search_shortcut("Meta+Unknown"),
            DEFAULT_SEARCH_SHORTCUT
        );
    }
}
