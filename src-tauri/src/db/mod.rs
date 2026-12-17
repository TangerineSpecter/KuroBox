pub mod repository;

use rusqlite::Connection;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create db directory: {e}"))?;
        }

        let conn = Connection::open(db_path)
            .map_err(|e| format!("failed to open SQLite database: {e}"))?;

        conn.execute_batch(include_str!("schema.sql"))
            .map_err(|e| format!("failed to initialize SQLite schema: {e}"))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn with_conn<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut Connection) -> rusqlite::Result<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| "database mutex poisoned".to_string())?;
        f(&mut guard).map_err(|e| format!("sqlite error: {e}"))
    }
}
