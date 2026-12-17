pub mod repository;

use rusqlite::Connection;
use std::collections::HashSet;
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

        ensure_migrations(&conn).map_err(|e| format!("failed to migrate SQLite schema: {e}"))?;

        conn.execute_batch(include_str!("schema.sql"))
            .map_err(|e| format!("failed to initialize SQLite schema: {e}"))?;

        backfill_overall_scores(&conn)
            .map_err(|e| format!("failed to backfill overall scores: {e}"))?;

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

/// 兼容旧版本已落盘数据库，按需补齐新增列（在创建新索引之前执行）。
fn ensure_migrations(conn: &Connection) -> rusqlite::Result<()> {
    if table_exists(conn, "assets")? {
        let cols = table_columns(conn, "assets")?;
        if !cols.contains("source_root") {
            conn.execute("ALTER TABLE assets ADD COLUMN source_root TEXT DEFAULT ''", [])?;
        }
    }

    if table_exists(conn, "asset_analysis")? {
        let cols = table_columns(conn, "asset_analysis")?;
        if !cols.contains("has_smile") {
            conn.execute(
                "ALTER TABLE asset_analysis ADD COLUMN has_smile INTEGER DEFAULT 0",
                [],
            )?;
        }
        if !cols.contains("feature_vec") {
            conn.execute("ALTER TABLE asset_analysis ADD COLUMN feature_vec BLOB", [])?;
        }
        if !cols.contains("overall_score") {
            conn.execute("ALTER TABLE asset_analysis ADD COLUMN overall_score REAL", [])?;
        }
    }

    Ok(())
}

/// 为历史已扫描但缺少 overall_score 的图片幂等回填 0~100 综合分。
fn backfill_overall_scores(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE asset_analysis
         SET overall_score = ROUND(
             MAX(0.0, MIN(100.0,
                 CASE
                     WHEN aesthetic_score IS NOT NULL THEN
                         0.50 * MIN(100.0, MAX(0.0, (aesthetic_score + 1.0) * 50.0))
                         + 0.35 * (COALESCE(blur_score, 55.0) * 0.72 + COALESCE(exposure_score, 75.0) * 0.28)
                         + 0.15 * 60.0
                     ELSE
                         0.75 * (COALESCE(blur_score, 55.0) * 0.72 + COALESCE(exposure_score, 75.0) * 0.28)
                         + 0.25 * 60.0
                 END
                 - CASE WHEN COALESCE(is_utility, 0) = 1 THEN 18.0 ELSE 0.0 END
                 - CASE WHEN COALESCE(has_closed_eye, 0) = 1 THEN 35.0 ELSE 0.0 END
                 - CASE WHEN COALESCE(blur_score, 55.0) < 18.0 THEN 30.0 ELSE 0.0 END
             )),
             1
         )
         WHERE overall_score IS NULL AND (aesthetic_score IS NOT NULL OR blur_score IS NOT NULL)",
        [],
    )?;
    Ok(())
}

fn table_exists(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

fn table_columns(conn: &Connection, table: &str) -> rusqlite::Result<HashSet<String>> {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&sql)?;
    let cols = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    Ok(cols)
}
