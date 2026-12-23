use crate::db::Database;
use crate::protocol::thumb::{thumb_cache_file, thumb_hd_cache_file};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub const THUMB_CACHE_MARKER_FILE: &str = ".cache_v2";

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
    pub maintenance: Arc<AtomicBool>,
    pub orphans: Arc<AtomicBool>,
    pub tasks: Arc<tokio::sync::RwLock<()>>,
    pub db: Database,
    pub thumb_cache_dir: PathBuf,
    pub model_dir: PathBuf,
    pub scan_progress: Arc<Mutex<ScanProgress>>,
    pub scan_cancel: Arc<AtomicBool>,
}

impl AppState {
    pub fn new(db: Database, thumb_cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&thumb_cache_dir);
        ensure_thumb_cache_version(&thumb_cache_dir);
        Self {
            maintenance: Default::default(),
            orphans: Default::default(),
            tasks: Default::default(),
            db,
            model_dir: thumb_cache_dir.with_file_name("siglip2"),
            thumb_cache_dir,
            scan_progress: Arc::new(Mutex::new(ScanProgress::default())),
            scan_cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn begin_task(&self) -> Result<tokio::sync::OwnedRwLockReadGuard<()>, String> {
        self.tasks
            .clone()
            .try_read_owned()
            .map_err(|_| "正在清理数据或更新应用，请稍后再试".into())
    }

    pub fn thumb_cache_path(&self, asset_id: i64) -> PathBuf {
        thumb_cache_file(&self.thumb_cache_dir, asset_id)
    }

    pub fn thumb_hd_cache_path(&self, asset_id: i64) -> PathBuf {
        thumb_hd_cache_file(&self.thumb_cache_dir, asset_id)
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

pub fn write_thumb_cache_marker(cache_dir: &Path) {
    let _ = std::fs::write(cache_dir.join(THUMB_CACHE_MARKER_FILE), b"v2\n");
}

fn ensure_thumb_cache_version(cache_dir: &Path) {
    let marker = cache_dir.join(THUMB_CACHE_MARKER_FILE);
    if marker.exists() {
        return;
    }
    // Never recursively remove an unverified legacy cache during app initialization.
    if !crate::commands::storage::safe_root(&marker) { return; }
    write_thumb_cache_marker(cache_dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installing_excludes_library_tasks_in_both_directions() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("thumbs");
        let state = AppState::new(Database::open(Path::new(":memory:")).unwrap(), root);
        let task = state.clone().begin_task().unwrap();
        assert!(state.tasks.try_write().is_err());
        drop(task);
        let install = state.tasks.try_write().unwrap();
        assert!(state.begin_task().is_err());
        drop(install);
        assert!(state.begin_task().is_ok());
    }
}
