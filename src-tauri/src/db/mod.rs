pub mod repository;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MIGRATION_VERSION_KEY: &str = "db_migration_version";
const HASH_MIGRATION_VERSION: i64 = 2;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    read_conn: Arc<Mutex<Option<Connection>>>,
    mutation_gen: Arc<AtomicU64>,
    overview_cache: Arc<Mutex<Option<(u64, i64, repository::LibraryOverview)>>>,
    ocr_counts_cache: Arc<Mutex<Option<(u64, (i64, i64, i64, i64))>>>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let is_memory = db_path == Path::new(":memory:");
        if !is_memory {
            if let Some(parent) = db_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create db directory: {e}"))?;
            }
        }

        let conn = Connection::open(db_path)
            .map_err(|e| format!("failed to open SQLite database: {e}"))?;
        let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");

        ensure_migrations(&conn).map_err(|e| format!("failed to migrate SQLite schema: {e}"))?;

        let current_ver = initialize_schema(&conn)
            .map_err(|e| format!("初始化数据库失败：{e}"))?;

        if current_ver < 1 {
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

            // 旧版回填成功后再记录版本，失败时下次启动仍会重试。
            record_migration_version(&conn).map_err(|e| format!("记录迁移版本失败：{e}"))?;
        } else {
            // 仅做轻量增量检查：将新满 90 天的普通截图归入 old_screenshot（走窄条件，不扫全表）
            let _ = backfill_rolling_old_screenshots(&conn);
        }

        // 文件库在 WAL 模式下建立独立只读连接，避免后台批处理写入锁住前台缩略图/搜索/概览查询。
        let reader = if is_memory {
            None
        } else {
            match Connection::open_with_flags(
                db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                Ok(rc) => {
                    let _ = rc.execute_batch(
                        "PRAGMA busy_timeout = 5000; PRAGMA query_only = ON; PRAGMA temp_store = MEMORY;",
                    );
                    Some(rc)
                }
                Err(_) => None,
            }
        };

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            read_conn: Arc::new(Mutex::new(reader)),
            mutation_gen: Arc::new(AtomicU64::new(1)),
            overview_cache: Arc::new(Mutex::new(None)),
            ocr_counts_cache: Arc::new(Mutex::new(None)),
        })
    }

    pub fn mutation_gen(&self) -> u64 {
        self.mutation_gen.load(Ordering::Acquire)
    }

    pub fn cached_overview(&self, threshold_mb: i64) -> Option<repository::LibraryOverview> {
        let gen = self.mutation_gen();
        let guard = self.overview_cache.lock().ok()?;
        let (cached_gen, cached_mb, ref ov) = *guard.as_ref()?;
        (cached_gen == gen && cached_mb == threshold_mb).then(|| ov.clone())
    }

    pub fn store_overview(&self, gen: u64, threshold_mb: i64, ov: repository::LibraryOverview) {
        if self.mutation_gen() == gen {
            if let Ok(mut guard) = self.overview_cache.lock() {
                *guard = Some((gen, threshold_mb, ov));
            }
        }
    }

    pub fn cached_ocr_counts(&self) -> Option<(i64, i64, i64, i64)> {
        let gen = self.mutation_gen();
        let guard = self.ocr_counts_cache.lock().ok()?;
        let (cached_gen, counts) = *guard.as_ref()?;
        (cached_gen == gen).then_some(counts)
    }

    pub fn store_ocr_counts(&self, gen: u64, counts: (i64, i64, i64, i64)) {
        if self.mutation_gen() == gen {
            if let Ok(mut guard) = self.ocr_counts_cache.lock() {
                *guard = Some((gen, counts));
            }
        }
    }

    pub fn detach(&self) -> Result<(), String> {
        // 先关闭只读连接，确保 Windows/macOS 完全释放文件句柄。
        if let Ok(mut rg) = self.read_conn.lock() {
            if let Some(rc) = rg.take() {
                let _ = rc.close();
            }
        }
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
        let res = f(&mut guard).map_err(|e| format!("sqlite error: {e}"));
        if res.is_ok() {
            self.mutation_gen.fetch_add(1, Ordering::Release);
        }
        res
    }

    /// 只读查询优先走独立的 WAL 只读连接，不与后台写入争抢写连接锁；内存库或已 detach 时自动回退到主连接。
    pub fn with_read_conn<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut Connection) -> rusqlite::Result<T>,
    {
        if let Ok(mut rg) = self.read_conn.lock() {
            if let Some(ref mut rc) = *rg {
                return f(rc).map_err(|e| format!("sqlite error: {e}"));
            }
        }
        self.with_conn(f)
    }
}

fn record_migration_version(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (MIGRATION_VERSION_KEY, HASH_MIGRATION_VERSION.to_string()),
    )?;
    Ok(())
}

fn initialize_schema(conn: &Connection) -> rusqlite::Result<i64> {
    // 连接级设置必须在事务外执行。
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
    let tx = conn.unchecked_transaction()?;
    let version = if table_exists(&tx, "app_settings")? {
        tx.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [MIGRATION_VERSION_KEY],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
    } else {
        0
    };

    if version < HASH_MIGRATION_VERSION {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS invalidate_replaced_photo;
             DROP TRIGGER IF EXISTS assets_ocr_fts_an_ai;",
        )?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    if version < HASH_MIGRATION_VERSION {
        // v2 改用区域均值 dHash，旧版字节哈希也可能来自同路径的旧文件。
        // 保留 scan_stage、缩略图和 Vision 分析，下次扫描按缺失哈希补算。
        tx.execute_batch(
            "UPDATE assets SET partial_hash = NULL, blake3_hash = NULL, phash = NULL
             WHERE partial_hash IS NOT NULL OR blake3_hash IS NOT NULL OR phash IS NOT NULL;",
        )?;
        if version >= 1 {
            record_migration_version(&tx)?;
        }
    }
    tx.commit()?;
    Ok(version)
}

/// 兼容旧版本已落盘数据库，按需补齐新增列（在创建新索引之前执行）。
fn ensure_migrations(conn: &Connection) -> rusqlite::Result<()> {
    if table_exists(conn, "ink_analysis")?
        && !table_columns(conn, "ink_analysis")?.contains("tone_version")
    {
        conn.execute("ALTER TABLE ink_analysis ADD COLUMN tone_version INTEGER NOT NULL DEFAULT 1", [])?;
    }

    if table_exists(conn, "scan_sources")? {
        let cols = table_columns(conn, "scan_sources")?;
        if !cols.contains("source_role") {
            conn.execute(
                "ALTER TABLE scan_sources ADD COLUMN source_role TEXT NOT NULL DEFAULT 'daily'",
                [],
            )?;
        }
    }

    if table_exists(conn, "assets")? {
        let cols = table_columns(conn, "assets")?;
        let legacy_cols = [
            ("source_root", "TEXT DEFAULT ''"),
            ("format_ext", "TEXT DEFAULT ''"),
            ("media_type", "TEXT DEFAULT 'image'"),
            ("is_cloud_only", "INTEGER DEFAULT 0"),
            ("duration", "REAL DEFAULT 0"),
            ("taken_at", "INTEGER"),
            ("width", "INTEGER DEFAULT 0"),
            ("height", "INTEGER DEFAULT 0"),
            ("media_subtypes", "INTEGER DEFAULT 0"),
            ("content_id", "TEXT"),
            ("partial_hash", "BLOB"),
            ("blake3_hash", "BLOB"),
            ("phash", "INTEGER"),
            ("scan_stage", "INTEGER DEFAULT 0"),
            ("reviewed", "INTEGER DEFAULT 0"),
            ("deleted_at", "INTEGER"),
            ("keep_count", "INTEGER NOT NULL DEFAULT 0"),
            ("last_reviewed_at", "INTEGER"),
            ("cooldown_until", "INTEGER"),
            ("is_locked", "INTEGER NOT NULL DEFAULT 0"),
        ];
        for (col, ddl) in legacy_cols {
            if !cols.contains(col) {
                conn.execute(&format!("ALTER TABLE assets ADD COLUMN {col} {ddl}"), [])?;
            }
        }
        if !cols.contains("rel_dir") {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "ALTER TABLE assets ADD COLUMN rel_dir TEXT NOT NULL DEFAULT ''",
                [],
            )?;
            backfill_rel_dirs(&tx)?;
            tx.commit()?;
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

    if table_exists(conn, "asset_culling")? {
        let cols = table_columns(conn, "asset_culling")?;
        if !cols.contains("photo_theme") {
            conn.execute(
                "ALTER TABLE asset_culling ADD COLUMN photo_theme TEXT NOT NULL DEFAULT 'general'",
                [],
            )?;
            if cols.contains("theme") {
                conn.execute(
                    "UPDATE asset_culling SET photo_theme = COALESCE(theme, 'general')",
                    [],
                )?;
            }
        }
        if !cols.contains("pick_locked") {
            conn.execute(
                "ALTER TABLE asset_culling ADD COLUMN pick_locked INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            conn.execute(
                "UPDATE asset_culling SET pick_locked = 1 WHERE user_rating IS NOT NULL",
                [],
            )?;
        }
        if !cols.contains("quality_score") {
            conn.execute("ALTER TABLE asset_culling ADD COLUMN quality_score REAL", [])?;
        }
        if !cols.contains("global_sharpness") {
            conn.execute("ALTER TABLE asset_culling ADD COLUMN global_sharpness REAL", [])?;
        }
        if !cols.contains("culling_reasons") {
            conn.execute(
                "ALTER TABLE asset_culling ADD COLUMN culling_reasons TEXT NOT NULL DEFAULT '[]'",
                [],
            )?;
            if cols.contains("cull_reasons") {
                conn.execute(
                    "UPDATE asset_culling SET culling_reasons = COALESCE(cull_reasons, '[]')",
                    [],
                )?;
            }
        }
        let theme_idx_cols: Vec<String> = {
            let mut stmt = conn.prepare("PRAGMA index_info(idx_culling_theme)")?;
            let mapped = stmt
                .query_map([], |r| r.get::<_, String>(2))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            mapped
        };
        if !theme_idx_cols.is_empty() && !theme_idx_cols.iter().any(|c| c == "photo_theme") {
            conn.execute("DROP INDEX IF EXISTS idx_culling_theme", [])?;
        }
    }

    if table_exists(conn, "persons")? {
        let cols = table_columns(conn, "persons")?;
        if !cols.contains("updated_at") {
            conn.execute(
                "ALTER TABLE persons ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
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

/// 根据 source_root 与 external_id 计算相对于根目录的标准化子目录路径（统一 `/` 分隔，兼容 Windows 盘符与大小写）。
pub fn compute_rel_dir(source_root: &str, external_id: &str) -> String {
    if source_root.is_empty() || external_id.is_empty() {
        return String::new();
    }
    let norm_root = source_root
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    let norm_file = external_id.replace('\\', "/");
    let Some((parent_raw, _filename)) = norm_file.rsplit_once('/') else {
        return String::new();
    };
    let parent = parent_raw.trim_end_matches('/');
    if parent.is_empty() || norm_root.is_empty() {
        return String::new();
    }

    // 优先精确匹配；若前缀长度一致且忽略大小写匹配（Windows 盘符/目录大小写差异），按字节长度切片保留原目录大小写
    let rel_raw = if parent == norm_root || parent.eq_ignore_ascii_case(&norm_root) {
        ""
    } else if parent.len() > norm_root.len()
        && parent.as_bytes()[norm_root.len()] == b'/'
        && (parent.starts_with(&norm_root)
            || parent[..norm_root.len()].eq_ignore_ascii_case(&norm_root))
    {
        &parent[norm_root.len() + 1..]
    } else {
        return String::new();
    };

    rel_raw
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != "." && *seg != "..")
        .collect::<Vec<_>>()
        .join("/")
}

fn backfill_rel_dirs(conn: &Connection) -> rusqlite::Result<()> {
    let rows: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, COALESCE(source_root, ''), external_id
             FROM assets
             WHERE source_type = 'local' AND COALESCE(rel_dir, '') = ''",
        )?;
        let mapped = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        mapped
    };
    if rows.is_empty() {
        return Ok(());
    }
    let mut upd = conn.prepare_cached("UPDATE assets SET rel_dir = ?2 WHERE id = ?1")?;
    for (id, root, ext_id) in rows {
        let rel = compute_rel_dir(&root, &ext_id);
        if !rel.is_empty() {
            upd.execute(rusqlite::params![id, rel])?;
        }
    }
    Ok(())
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

/// 轻量增量检查：仅为新超过 90 天的非收藏普通截图补齐 `old_screenshot`（窄条件，不扫描全表）。
fn backfill_rolling_old_screenshots(conn: &Connection) -> rusqlite::Result<()> {
    use crate::db::repository::{SUBTYPE_FAVORITE, SUBTYPE_SCREENSHOT};
    use crate::engine::utility::OLD_SCREENSHOT_MIN_DAYS;
    use chrono::Utc;
    use rusqlite::params;

    let now = Utc::now().timestamp();
    let cutoff = now - OLD_SCREENSHOT_MIN_DAYS * 86400;
    let candidates: Vec<(i64, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT a.id, COALESCE(a.taken_at, a.mtime)
             FROM assets a
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE a.deleted_at IS NULL
               AND a.media_type = 'image'
               AND (COALESCE(a.media_subtypes, 0) & ?1) != 0
               AND (COALESCE(a.media_subtypes, 0) & ?2) = 0
               AND COALESCE(a.taken_at, a.mtime) > 0
               AND COALESCE(a.taken_at, a.mtime) <= ?3
               AND an.utility_category IS NULL",
        )?;
        let rows = stmt
            .query_map(
                params![SUBTYPE_SCREENSHOT as i64, SUBTYPE_FAVORITE as i64, cutoff],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };

    if candidates.is_empty() {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    {
        let mut upsert = tx.prepare(
            "INSERT INTO asset_analysis (asset_id, is_utility, utility_category, utility_reason)
             VALUES (?1, 1, 'old_screenshot', ?2)
             ON CONFLICT(asset_id) DO UPDATE SET
               is_utility = 1,
               utility_category = 'old_screenshot',
               utility_reason = excluded.utility_reason
             WHERE asset_analysis.utility_category IS NULL",
        )?;
        for (asset_id, taken_at) in candidates {
            let age_days = ((now - taken_at) / 86400).max(OLD_SCREENSHOT_MIN_DAYS);
            let reason = format!("超过 {OLD_SCREENSHOT_MIN_DAYS} 天的历史截图（已存放 {age_days} 天）");
            upsert.execute(params![asset_id, reason])?;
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
    fn upgrade_v1_invalidates_hashes_once_and_replaces_triggers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("upgrade.db");
        let db = Database::open(&path).unwrap();
        db.with_conn(|conn| {
            conn.execute_batch(
                "UPDATE app_settings SET value = '1' WHERE key = 'db_migration_version';
                 DROP TRIGGER invalidate_replaced_photo;
                 CREATE TRIGGER invalidate_replaced_photo AFTER UPDATE OF mtime ON assets
                 BEGIN DELETE FROM asset_analysis WHERE asset_id = NEW.id; END;
                 DROP TRIGGER assets_ocr_fts_an_ai;
                 CREATE TRIGGER assets_ocr_fts_an_ai AFTER INSERT ON asset_analysis
                 BEGIN SELECT 1; END;
                 INSERT INTO assets(id, source_type, external_id, filename, file_size, mtime,
                                    partial_hash, blake3_hash, phash, scan_stage)
                 VALUES (1, 'local', '/a.jpg', 'a.jpg', 20, 1, zeroblob(32), zeroblob(32), 42, 3),
                        (2, 'photokit', 'b', 'b.jpg', 20, 1, NULL, NULL, 43, 3);
                 INSERT INTO asset_analysis(asset_id, aesthetic_score) VALUES (1, 0.75);
                 INSERT INTO asset_culling(asset_id, pick_flag) VALUES (1, -1);",
            )
        }).unwrap();
        drop(db);

        let db = Database::open(&path).unwrap();
        let rows = db.load_active_assets_for_pipeline().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|a| a.phash.is_none() && a.scan_stage == 3));
        assert_eq!(rows[0].aesthetic_score, Some(0.75));
        assert!(rows[0].partial_hash.is_none() && rows[0].blake3_hash.is_none());
        db.with_conn(|conn| {
            let flag: i32 = conn.query_row("SELECT pick_flag FROM asset_culling", [], |r| r.get(0))?;
            assert_eq!(flag, -1);
            conn.execute_batch(
                "INSERT INTO asset_analysis(asset_id, ocr_text) VALUES (2, '文字');
                 UPDATE assets SET partial_hash = zeroblob(32), blake3_hash = zeroblob(32),
                                   phash = 77 WHERE id = 1;",
            )?;
            let text: String = conn.query_row(
                "SELECT ocr_text FROM assets_ocr_fts WHERE rowid = 2", [], |r| r.get(0),
            )?;
            assert_eq!(text, "文字");
            Ok(())
        }).unwrap();
        drop(db);

        let db = Database::open(&path).unwrap();
        let rows = db.load_active_assets_for_pipeline().unwrap();
        assert_eq!(rows[0].phash, Some(77));
        assert!(rows[0].partial_hash.is_some() && rows[0].blake3_hash.is_some());
        db.with_conn(|conn| {
            conn.execute("UPDATE assets SET mtime = 2 WHERE id = 1", [])?;
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM asset_culling", [], |r| r.get(0))?;
            assert_eq!(count, 0);
            Ok(())
        }).unwrap();
    }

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

    #[test]
    fn compute_rel_dir_handles_windows_case_and_utf8_paths() {
        assert_eq!(
            compute_rel_dir("/Users/a/Photos", "/Users/a/Photos/2026/旅拍/IMG_001.JPG"),
            "2026/旅拍"
        );
        assert_eq!(
            compute_rel_dir(r"D:\Photos\", r"d:\photos\2026\日本\a.arw"),
            "2026/日本"
        );
        assert_eq!(compute_rel_dir(r"D:\", r"D:\a.jpg"), "");
        assert_eq!(
            compute_rel_dir("/Users/a/Photos", "/Users/a/Photos2/a.jpg"),
            ""
        );
        assert_eq!(
            compute_rel_dir("/Users/a/照片库", "/Users/a/照片库/人像/精选/a.arw"),
            "人像/精选"
        );
    }

    #[test]
    fn migrate_legacy_asset_culling_rebuilds_theme_index_and_adds_pick_locked() {
        let root = std::env::temp_dir().join("kurobox_legacy_culling_migration_test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp dir");
        let db_path = root.join("legacy.db");

        {
            let conn = Connection::open(&db_path).expect("open legacy db");
            conn.execute_batch(
                "CREATE TABLE assets (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    source_type TEXT NOT NULL,
                    external_id TEXT NOT NULL UNIQUE,
                    filename TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    mtime INTEGER NOT NULL
                );
                INSERT INTO assets (source_type, external_id, filename, file_size, mtime)
                VALUES ('local', '/tmp/a.arw', 'a.arw', 1024, 1);
                INSERT INTO assets (source_type, external_id, filename, file_size, mtime)
                VALUES ('local', '/tmp/b.arw', 'b.arw', 2048, 2);
                CREATE TABLE asset_culling (
                    asset_id INTEGER PRIMARY KEY,
                    ai_rating INTEGER NOT NULL DEFAULT 0,
                    user_rating INTEGER,
                    pick_flag INTEGER NOT NULL DEFAULT 0,
                    theme TEXT NOT NULL DEFAULT 'general',
                    subject_sharpness REAL,
                    highlight_clip_pct REAL,
                    shadow_clip_pct REAL,
                    cull_reasons TEXT NOT NULL DEFAULT '[]',
                    xmp_synced_at INTEGER,
                    updated_at INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX idx_culling_theme ON asset_culling(theme);
                INSERT INTO asset_culling (asset_id, ai_rating, user_rating, pick_flag, theme, cull_reasons, updated_at)
                VALUES (1, 4, 5, 1, 'portrait', '[\"主体锐利\"]', 100);
                INSERT INTO asset_culling (asset_id, ai_rating, user_rating, pick_flag, theme, cull_reasons, updated_at)
                VALUES (2, 2, NULL, -1, 'night', '[\"暗部噪点\"]', 200);",
            )
            .expect("seed legacy schema");
        }

        let db = Database::open(&db_path).expect("reopen and migrate db");
        db.with_conn(|conn| {
            let row1: (String, String, i32) = conn.query_row(
                "SELECT photo_theme, culling_reasons, pick_locked FROM asset_culling WHERE asset_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(row1.0, "portrait");
            assert_eq!(row1.1, "[\"主体锐利\"]");
            assert_eq!(row1.2, 1);

            let row2: (String, String, i32) = conn.query_row(
                "SELECT photo_theme, culling_reasons, pick_locked FROM asset_culling WHERE asset_id = 2",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(row2.0, "night");
            assert_eq!(row2.1, "[\"暗部噪点\"]");
            assert_eq!(row2.2, 0);

            let idx_cols: Vec<String> = {
                let mut stmt = conn.prepare("PRAGMA index_info(idx_culling_theme)")?;
                let mapped = stmt
                    .query_map([], |r| r.get::<_, String>(2))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                mapped
            };
            assert_eq!(idx_cols, vec!["photo_theme".to_string()]);
            Ok(())
        })
        .expect("verify migrated schema");

        let _ = std::fs::remove_dir_all(&root);
    }
}
