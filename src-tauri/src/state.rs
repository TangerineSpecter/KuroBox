use crate::db::Database;
use crate::protocol::thumb::thumb_cache_file;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub is_running: bool,
    pub stage: u8,
    pub stage_label: String,
    pub source_name: String,
    pub processed: usize,
    pub total: usize,
    pub duplicates_found: usize,
    pub similar_groups_found: usize,
    pub last_error: Option<String>,
}

impl Default for ScanProgress {
    fn default() -> Self {
        Self {
            is_running: false,
            stage: 0,
            stage_label: "就绪".into(),
            source_name: String::new(),
            processed: 0,
            total: 0,
            duplicates_found: 0,
            similar_groups_found: 0,
            last_error: None,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub thumb_cache_dir: PathBuf,
    pub scan_progress: Arc<Mutex<ScanProgress>>,
    pub scan_cancel: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(db: Database, thumb_cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&thumb_cache_dir);
        Self {
            db,
            thumb_cache_dir,
            scan_progress: Arc::new(Mutex::new(ScanProgress::default())),
            scan_cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn thumb_cache_path(&self, asset_id: i64) -> PathBuf {
        thumb_cache_file(&self.thumb_cache_dir, asset_id)
    }

    pub fn current_progress(&self) -> ScanProgress {
        self.scan_progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update_progress<F>(&self, f: F) -> ScanProgress
    where
        F: FnOnce(&mut ScanProgress),
    {
        if let Ok(mut guard) = self.scan_progress.lock() {
            f(&mut guard);
            guard.clone()
        } else {
            ScanProgress::default()
        }
    }
}
