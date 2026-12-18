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

        reconcile_blurry_utility_rules(&conn)
            .map_err(|e| format!("failed to reconcile blurry utility rules: {e}"))?;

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

/// 幂等修正历史库中被旧规则误归入 `blurry` 的截图、非相机格式动图/网图与含 OCR 文字图片。
fn reconcile_blurry_utility_rules(conn: &Connection) -> rusqlite::Result<()> {
    const NON_CAMERA_OR_OCR_EXPR: &str = "(
        a.media_type != 'image'
        OR (COALESCE(a.media_subtypes, 0) & 2) != 0
        OR LTRIM(LOWER(COALESCE(a.format_ext, '')), '.') IN ('png', 'gif', 'webp', 'bmp', 'svg', 'ico', 'avif')
        OR (
            TRIM(COALESCE(a.format_ext, '')) = ''
            AND (
                LOWER(a.filename) LIKE '%.png'
                OR LOWER(a.filename) LIKE '%.gif'
                OR LOWER(a.filename) LIKE '%.webp'
                OR LOWER(a.filename) LIKE '%.bmp'
                OR LOWER(a.filename) LIKE '%.svg'
                OR LOWER(a.filename) LIKE '%.ico'
                OR LOWER(a.filename) LIKE '%.avif'
            )
        )
        OR LENGTH(
            REPLACE(
                REPLACE(
                    REPLACE(
                        REPLACE(COALESCE(asset_analysis.ocr_summary, ''), ' ', ''),
                        char(10), ''
                    ),
                    char(13), ''
                ),
                char(9), ''
            )
        ) >= 6
    )";

    // 1. 若属于小尺寸表情包/低清图，将其重新归类为 `meme`（默认不勾选）
    let migrate_meme_sql = format!(
        "UPDATE asset_analysis
         SET is_utility = 1,
             utility_category = 'meme',
             utility_reason = (
                 SELECT '低清小图或表情包（' || a.width || '×' || a.height || '）'
                 FROM assets a
                 WHERE a.id = asset_analysis.asset_id
             )
         WHERE utility_category = 'blurry'
           AND EXISTS (
               SELECT 1
               FROM assets a
               WHERE a.id = asset_analysis.asset_id
                 AND a.media_type = 'image'
                 AND MAX(COALESCE(a.width, 0), COALESCE(a.height, 0)) > 0
                 AND MAX(COALESCE(a.width, 0), COALESCE(a.height, 0)) < 600
                 AND {NON_CAMERA_OR_OCR_EXPR}
           )"
    );
    conn.execute(&migrate_meme_sql, [])?;

    // 2. 其余被误判的截图 / PNG / 明显文字图片清除 `blurry` 标记
    let clear_blurry_sql = format!(
        "UPDATE asset_analysis
         SET is_utility = 0,
             utility_category = NULL,
             utility_reason = NULL
         WHERE utility_category = 'blurry'
           AND EXISTS (
               SELECT 1
               FROM assets a
               WHERE a.id = asset_analysis.asset_id
                 AND {NON_CAMERA_OR_OCR_EXPR}
           )"
    );
    conn.execute(&clear_blurry_sql, [])?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_blurry_utility_rules_clears_screenshots_and_migrates_memes() {
        let root = std::env::temp_dir().join("kurobox_reconcile_blurry_test");
        let _ = std::fs::remove_dir_all(&root);
        let db_path = root.join("test.db");

        let db = Database::open(&db_path).expect("open db");
        db.with_conn(|conn| {
            // 1. 大图 PNG 截图 -> 应清除 blurry
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, width, height, media_subtypes)
                 VALUES ('local', '/tmp/s1.png', 'IMG_8083.PNG', 'png', 'image', 1000, 1, 1179, 2556, 2)",
                [],
            )?;
            let id1 = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason, blur_score, exposure_score)
                 VALUES (?1, 1, 'blurry', '画面严重过曝/纯黑疑似口袋误拍', 65.0, 4.0)",
                [id1],
            )?;

            // 2. 小尺寸 GIF 表情包 -> 应转为 meme
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, width, height, media_subtypes)
                 VALUES ('local', '/tmp/m1.gif', 'IMG_8137.GIF', 'gif', 'image', 500, 1, 420, 420, 0)",
                [],
            )?;
            let id2 = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason, blur_score, exposure_score)
                 VALUES (?1, 1, 'blurry', '画面严重过曝/纯黑疑似口袋误拍', 40.0, 2.0)",
                [id2],
            )?;

            // 3. 无 OCR 实拍黑图 JPG -> 保持 blurry
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, width, height, media_subtypes)
                 VALUES ('local', '/tmp/p1.jpg', 'IMG_9001.JPG', 'jpg', 'image', 2000, 1, 4032, 3024, 0)",
                [],
            )?;
            let id3 = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason, blur_score, exposure_score)
                 VALUES (?1, 1, 'blurry', '画面严重过曝/纯黑疑似口袋误拍', 3.0, 0.0)",
                [id3],
            )?;

            reconcile_blurry_utility_rules(conn)?;

            let r1: (i32, Option<String>) = conn.query_row(
                "SELECT is_utility, utility_category FROM asset_analysis WHERE asset_id = ?1",
                [id1],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert_eq!(r1, (0, None));

            let r2: (i32, Option<String>, Option<String>) = conn.query_row(
                "SELECT is_utility, utility_category, utility_reason FROM asset_analysis WHERE asset_id = ?1",
                [id2],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(r2.0, 1);
            assert_eq!(r2.1.as_deref(), Some("meme"));
            assert!(r2.2.as_deref().unwrap_or("").contains("420×420"));

            let r3: (i32, Option<String>) = conn.query_row(
                "SELECT is_utility, utility_category FROM asset_analysis WHERE asset_id = ?1",
                [id3],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert_eq!(r3, (1, Some("blurry".to_string())));
            Ok(())
        })
        .expect("reconcile assertions");

        let _ = std::fs::remove_dir_all(&root);
    }
}
