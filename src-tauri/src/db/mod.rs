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

        backfill_extended_utility_rules(&conn)
            .map_err(|e| format!("failed to backfill extended utility rules: {e}"))?;

        backfill_ocr_fts_index(&conn)
            .map_err(|e| format!("failed to backfill OCR FTS index: {e}"))?;

        backfill_cleanup_log_filenames(&conn)
            .map_err(|e| format!("failed to backfill cleanup log filenames: {e}"))?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn detach(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            let old = std::mem::replace(conn, Connection::open_in_memory()?);
            if let Err((old, e)) = old.close() {
                *conn = old;
                return Err(e);
            }
            Ok(())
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
    if table_exists(conn, "ink_analysis")?
        && !table_columns(conn, "ink_analysis")?.contains("tone_version")
    {
        conn.execute("ALTER TABLE ink_analysis ADD COLUMN tone_version INTEGER NOT NULL DEFAULT 1", [])?;
    }

    if table_exists(conn, "assets")? {
        let cols = table_columns(conn, "assets")?;
        if !cols.contains("source_root") {
            conn.execute("ALTER TABLE assets ADD COLUMN source_root TEXT DEFAULT ''", [])?;
        }
        if !cols.contains("keep_count") {
            conn.execute(
                "ALTER TABLE assets ADD COLUMN keep_count INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !cols.contains("last_reviewed_at") {
            conn.execute("ALTER TABLE assets ADD COLUMN last_reviewed_at INTEGER", [])?;
        }
        if !cols.contains("cooldown_until") {
            conn.execute("ALTER TABLE assets ADD COLUMN cooldown_until INTEGER", [])?;
        }
        if !cols.contains("is_locked") {
            conn.execute(
                "ALTER TABLE assets ADD COLUMN is_locked INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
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
        if !cols.contains("ocr_text") {
            conn.execute("ALTER TABLE asset_analysis ADD COLUMN ocr_text TEXT", [])?;
        }
        if !cols.contains("ocr_status") {
            conn.execute(
                "ALTER TABLE asset_analysis ADD COLUMN ocr_status INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
    }

    if table_exists(conn, "cleanup_logs")? {
        let cols = table_columns(conn, "cleanup_logs")?;
        if !cols.contains("filename") {
            conn.execute("ALTER TABLE cleanup_logs ADD COLUMN filename TEXT", [])?;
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

/// 幂等为历史库回填「长截图与网图 (`long_or_web`)」与「超期普通截图 (`old_screenshot`)」，绝不覆盖已有废片分类或收藏项。
fn backfill_extended_utility_rules(conn: &Connection) -> rusqlite::Result<()> {
    use crate::db::repository::{SUBTYPE_FAVORITE, SUBTYPE_SCREENSHOT};
    use crate::engine::utility::{detect_long_or_web_reason, OLD_SCREENSHOT_MIN_DAYS};
    use chrono::Utc;
    use rusqlite::params;

    let now = Utc::now().timestamp();
    let candidates: Vec<(i64, String, i32, i32, u32, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT a.id, a.filename, COALESCE(a.width, 0), COALESCE(a.height, 0),
                    COALESCE(a.media_subtypes, 0), COALESCE(a.taken_at, a.mtime)
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE a.deleted_at IS NULL
               AND a.media_type = 'image'
               AND (COALESCE(a.media_subtypes, 0) & ?1) = 0
               AND an.utility_category IS NULL",
        )?;
        let rows = stmt
            .query_map([SUBTYPE_FAVORITE as i64], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i32>(2)?,
                    r.get::<_, i32>(3)?,
                    r.get::<_, i64>(4)? as u32,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };

    if candidates.is_empty() {
        return Ok(());
    }

    let mut updates: Vec<(i64, &'static str, String)> = Vec::new();
    for (id, filename, width, height, subtypes, taken_at) in candidates {
        if let Some(reason) = detect_long_or_web_reason(&filename, width, height, subtypes) {
            updates.push((id, "long_or_web", reason));
            continue;
        }
        if (subtypes & SUBTYPE_SCREENSHOT) != 0 {
            let age_days = if taken_at > 0 && now > taken_at {
                (now - taken_at) / 86400
            } else {
                0
            };
            if age_days >= OLD_SCREENSHOT_MIN_DAYS {
                updates.push((
                    id,
                    "old_screenshot",
                    format!("超过 {OLD_SCREENSHOT_MIN_DAYS} 天的历史截图（已存放 {age_days} 天）"),
                ));
            }
        }
    }

    if updates.is_empty() {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    {
        let mut upsert = tx.prepare(
            "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason)
             VALUES (?1, 1, ?2, ?3)
             ON CONFLICT(asset_id) DO UPDATE SET
               is_utility = 1,
               utility_category = excluded.utility_category,
               utility_reason = excluded.utility_reason
             WHERE asset_analysis.utility_category IS NULL",
        )?;
        for (asset_id, category, reason) in updates {
            upsert.execute(params![asset_id, category, reason])?;
        }
    }
    tx.commit()?;

    Ok(())
}

/// 幂等同步旧版 ocr_summary 到 ocr_text，清理孤儿 FTS 行并增量补齐缺失的活跃资产。
fn backfill_ocr_fts_index(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE asset_analysis
         SET ocr_text = ocr_summary,
             ocr_status = 1
         WHERE ocr_text IS NULL
           AND ocr_summary IS NOT NULL
           AND TRIM(ocr_summary) != ''",
        [],
    )?;

    conn.execute(
        "DELETE FROM assets_ocr_fts
         WHERE rowid NOT IN (SELECT id FROM assets WHERE deleted_at IS NULL)",
        [],
    )?;

    conn.execute(
        "INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
         SELECT a.id, COALESCE(a.filename, ''), COALESCE(an.ocr_text, '')
         FROM assets a
         LEFT JOIN asset_analysis an ON an.asset_id = a.id
         WHERE a.deleted_at IS NULL
           AND a.id NOT IN (SELECT rowid FROM assets_ocr_fts)
           AND (TRIM(COALESCE(an.ocr_text, '')) != '' OR TRIM(COALESCE(a.filename, '')) != '')",
        [],
    )?;
    Ok(())
}

/// 幂等为历史 cleanup_logs 回填真实文件名（优先从关联的 assets 记录读取）。
fn backfill_cleanup_log_filenames(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE cleanup_logs
         SET filename = (SELECT a.filename FROM assets a WHERE a.id = cleanup_logs.asset_id)
         WHERE (filename IS NULL OR TRIM(filename) = '')
           AND asset_id IS NOT NULL
           AND EXISTS (
               SELECT 1 FROM assets a
               WHERE a.id = cleanup_logs.asset_id
                 AND TRIM(COALESCE(a.filename, '')) != ''
           )",
        [],
    )?;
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

    #[test]
    fn backfill_extended_utility_rules_classifies_old_screenshots_and_web_images_safely() {
        use crate::db::repository::{SUBTYPE_FAVORITE, SUBTYPE_SCREENSHOT};
        use chrono::Utc;

        let root = std::env::temp_dir().join("kurobox_backfill_extended_utility_test");
        let _ = std::fs::remove_dir_all(&root);
        let db_path = root.join("test.db");

        let now = Utc::now().timestamp();
        let old_ts = now - 120 * 86400;
        let recent_ts = now - 10 * 86400;

        let db = Database::open(&db_path).expect("open db");
        db.with_conn(|conn| {
            // 1. 超过 90 天普通截图 -> old_screenshot
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, width, height, media_subtypes)
                 VALUES ('local', '/tmp/u1.png', 'IMG_7001.PNG', 'png', 'image', 1000, ?1, ?1, 1179, 2556, ?2)",
                rusqlite::params![old_ts, SUBTYPE_SCREENSHOT as i64],
            )?;
            let id_old_shot = conn.last_insert_rowid();

            // 2. 收藏的超期截图 -> 受保护，不回填
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, width, height, media_subtypes)
                 VALUES ('local', '/tmp/u2.png', 'IMG_7002.PNG', 'png', 'image', 1000, ?1, ?1, 1179, 2556, ?2)",
                rusqlite::params![old_ts, (SUBTYPE_SCREENSHOT | SUBTYPE_FAVORITE) as i64],
            )?;
            let id_fav_shot = conn.last_insert_rowid();

            // 3. 纵向滚动长截图 -> long_or_web
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, width, height, media_subtypes)
                 VALUES ('local', '/tmp/u3.png', 'IMG_7003.PNG', 'png', 'image', 1500, ?1, ?1, 1179, 5200, ?2)",
                rusqlite::params![recent_ts, SUBTYPE_SCREENSHOT as i64],
            )?;
            let id_tall_shot = conn.last_insert_rowid();

            // 4. CDN 哈希网图（无截图标记，已有评分记录但未归类） -> long_or_web 且保留原有评分
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, width, height, media_subtypes)
                 VALUES ('local', '/tmp/u4.png', 'a00370667d7f4b9a2ecf4f0f91234567.png', 'png', 'image', 900, ?1, ?1, 1080, 1440, 0)",
                rusqlite::params![recent_ts],
            )?;
            let id_cdn_web = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, overall_score, is_utility) VALUES (?1, 52.0, 0)",
                [id_cdn_web],
            )?;

            // 5. 已有 document 分类的超期截图 -> 绝不覆盖既有 utility_category
            conn.execute(
                "INSERT INTO assets (source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, width, height, media_subtypes)
                 VALUES ('local', '/tmp/u5.jpg', 'mmexport12345678.jpg', 'jpg', 'image', 1200, ?1, ?1, 1080, 1920, 0)",
                rusqlite::params![old_ts],
            )?;
            let id_existing_doc = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason)
                 VALUES (?1, 1, 'document', '疑似发票文档')",
                [id_existing_doc],
            )?;

            backfill_extended_utility_rules(conn)?;

            let cat1: Option<String> = conn
                .query_row(
                    "SELECT utility_category FROM asset_analysis WHERE asset_id = ?1",
                    [id_old_shot],
                    |r| r.get(0),
                )
                .ok()
                .flatten();
            assert_eq!(cat1.as_deref(), Some("old_screenshot"));

            let fav_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM asset_analysis WHERE asset_id = ?1",
                [id_fav_shot],
                |r| r.get(0),
            )?;
            assert_eq!(fav_count, 0);

            let cat3: Option<String> = conn.query_row(
                "SELECT utility_category FROM asset_analysis WHERE asset_id = ?1",
                [id_tall_shot],
                |r| r.get(0),
            )?;
            assert_eq!(cat3.as_deref(), Some("long_or_web"));

            let (cat4, score4): (Option<String>, Option<f64>) = conn.query_row(
                "SELECT utility_category, overall_score FROM asset_analysis WHERE asset_id = ?1",
                [id_cdn_web],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            assert_eq!(cat4.as_deref(), Some("long_or_web"));
            assert_eq!(score4, Some(52.0));

            let cat5: Option<String> = conn.query_row(
                "SELECT utility_category FROM asset_analysis WHERE asset_id = ?1",
                [id_existing_doc],
                |r| r.get(0),
            )?;
            assert_eq!(cat5.as_deref(), Some("document"));

            Ok(())
        })
        .expect("backfill assertions");

        let _ = std::fs::remove_dir_all(&root);
    }
}
