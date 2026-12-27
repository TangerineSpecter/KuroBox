pub mod commands;
pub mod db;
pub mod engine;
pub mod ffi;
pub mod pipeline;
pub mod platform;
pub mod protocol;
pub mod scanner;
pub mod state;
#[cfg(test)]
mod pbt;
#[cfg(test)]
mod bug_pbt;
mod updates;

use crate::db::Database;
use crate::protocol::thumb::handle_thumb_protocol;
use crate::state::AppState;
use std::path::PathBuf;
use tauri::Manager;

fn resolve_data_dirs(app: &tauri::App) -> (PathBuf, PathBuf) {
    let base_dir = app
        .path()
        .app_data_dir()
        .or_else(|_| {
            dirs::data_local_dir()
                .map(|p| p.join("KuroBox"))
                .ok_or_else(|| tauri::Error::AssetNotFound("app_data_dir".into()))
        })
        .unwrap_or_else(|_| PathBuf::from(".kurobox"));

    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| base_dir.join("cache"))
        .join("thumbs");

    (base_dir.join("kurobox.db"), cache_dir)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("thumb", handle_thumb_protocol)
        .setup(|app| {
            let (db_path, thumb_cache_dir) = resolve_data_dirs(app);
            // Prevent a second KuroBox process writing during a reset or model switch.
            // Windows 无法直接打开目录句柄加文件锁，统一改为锁定专用 .instance.lock 文件。
            let app_root = db_path.parent().ok_or("应用目录无效")?;
            std::fs::create_dir_all(app_root)?;
            let lock_path = app_root.join(".instance.lock");
            let instance = std::fs::OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .open(&lock_path)?;
            instance.try_lock().map_err(|_| "无法独占应用目录，请关闭其他 KuroBox 实例")?;
            app.manage(instance);
            let recovering = db_path.with_file_name(".cleanup-pending").exists();
            let db = Database::open(if recovering { std::path::Path::new(":memory:") } else { &db_path })
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let saved_settings = db
                .get_setting("app_settings_v1")
                .ok()
                .flatten()
                .and_then(|json| serde_json::from_str::<commands::settings::AppSettingsDto>(&json).ok())
                .unwrap_or_default();
            protocol::thumb::set_offline(saved_settings.original_policy == commands::settings::OriginalPolicy::Offline);
            commands::settings::apply_app_icon(
                Some(app.handle()),
                &saved_settings.app_icon,
                &saved_settings.app_icon_backdrop,
            );
            let mut state = AppState::new(db, thumb_cache_dir);
            state.model_dir = db_path.with_file_name("siglip2");
            #[cfg(target_os = "windows")]
            {
                platform::windows::siglip::set_shared_model_dir(state.model_dir.clone());
                platform::windows::ocr::set_ocr_model_dir(db_path.with_file_name("ppocr"));
            }
            if !recovering { commands::storage::schedule(&state, false); }
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::storage::storage_report,
            commands::storage::storage_pending,
            commands::storage::dismiss_cleanup,
            commands::storage::clean_storage,
            commands::studio::studio_run,
            commands::studio::studio_cancel,
            commands::studio::studio_status,
            updates::check_update,
            updates::install_update,
            engine::semantic::semantic_status,
            engine::semantic::manage_semantic,
            engine::semantic::semantic_neighbors,
            engine::semantic::graph::semantic_graph_overview,
            engine::semantic::graph::semantic_graph_topic,
            engine::semantic::graph::semantic_graph_photo,
            engine::semantic::graph::semantic_graph_random_seed,
            commands::scan::start_local_scan,
            commands::scan::start_photokit_scan,
            commands::scan::rescan_all_sources,
            commands::scan::cancel_scan,
            commands::scan::get_scan_progress,
            commands::scan::list_scan_sources,
            commands::scan::remove_scan_source,
            commands::scan::request_photokit_permission,
            commands::scan::recluster_groups,
            commands::scan::start_vision_scoring,
            commands::library::get_library_overview,
            commands::library::get_category_assets,
            commands::library::query_assets,
            commands::library::get_asset_groups,
            commands::library::cleanup_assets,
            commands::library::slim_live_photos,
            commands::library::mark_asset_reviewed,
            commands::library::mark_assets_reviewed,
            commands::library::get_smart_swipe_deck,
            commands::library::set_asset_locked,
            commands::library::get_preference_model_stats,
            commands::library::reset_preference_model,
            commands::library::reveal_in_finder,
            commands::library::get_cleanup_logs,
            commands::library::get_photokit_albums,
            commands::library::preview_album_deletion,
            commands::library::delete_photokit_album,
            commands::library::get_photokit_album_assets,
            commands::settings::get_app_settings,
            commands::settings::save_app_settings,
            commands::settings::get_system_capabilities,
            commands::search::hybrid_search_assets,
            commands::search::get_ocr_index_status,
            commands::search::start_ocr_backfill,
            commands::search::get_asset_ocr_text,
            commands::search::semantic_text_status,
            commands::search::manage_semantic_text,
            commands::search::ocr_model_status,
            commands::search::manage_ocr_model,
            commands::culling::set_scan_source_role,
            commands::culling::list_folder_nodes,
            commands::culling::run_folder_culling,
            commands::culling::query_culling_assets,
            commands::culling::update_asset_culling,
            commands::culling::export_culling_xmp,
            commands::culling::cleanup_culling_rejects,
            commands::culling::list_persons,
            commands::culling::rename_person,
            commands::culling::merge_persons,
            commands::culling::get_portrait_overview,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KuroBox desktop application");
}
