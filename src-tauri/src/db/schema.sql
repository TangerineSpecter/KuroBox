-- 资产主表（支持断点续传、增量比对与云端状态标记）
CREATE TABLE IF NOT EXISTS assets (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    source_type     TEXT NOT NULL,          -- 'local' | 'photokit'
    source_root     TEXT DEFAULT '',        -- 所属根目录路径或 'macos-photos-library'
    rel_dir         TEXT NOT NULL DEFAULT '', -- 相对于 source_root 的子目录路径（统一 '/' 分隔）
    external_id     TEXT NOT NULL UNIQUE,   -- 文件绝对路径 或 PHAsset.localIdentifier
    filename        TEXT NOT NULL,
    format_ext      TEXT DEFAULT '',        -- 'heic' | 'jpg' | 'png' | 'mov' | 'mp4' | 'raw' ...
    media_type      TEXT DEFAULT 'image',   -- 'image' | 'video'
    is_cloud_only   INTEGER DEFAULT 0,      -- 1 表示原文件仅在 iCloud 云端
    file_size       INTEGER NOT NULL,       -- 本地字节数 或 PhotoKit 无下载读取的 dataSize
    duration        REAL DEFAULT 0,         -- 视频时长（秒）
    mtime           INTEGER NOT NULL,
    taken_at        INTEGER,                -- EXIF / 拍摄时间戳（用于时间窗口聚类）
    width           INTEGER DEFAULT 0,
    height          INTEGER DEFAULT 0,
    media_subtypes  INTEGER DEFAULT 0,      -- 位掩码：1=LivePhoto 2=Screenshot 4=Burst 8=RAW 16=Favorite 32=ScreenRecording
    content_id      TEXT,                   -- Live Photo 配对标识或 Burst ID
    partial_hash    BLOB,                   -- 头尾 16KB 哈希（仅本地文件）
    blake3_hash     BLOB,                   -- 全量去重哈希（仅本地文件）
    phash           INTEGER,                -- 64-bit 感知哈希
    scan_stage      INTEGER DEFAULT 0,      -- 0:元数据 1:去重 2:缩略图 3:Vision完成
    reviewed        INTEGER DEFAULT 0,      -- 1:用户已整理确认保留
    keep_count      INTEGER NOT NULL DEFAULT 0, -- 累计保留次数（用于指数退避冷却）
    last_reviewed_at INTEGER,               -- 最近一次保留确认时间戳
    cooldown_until  INTEGER,                -- 冷却截止时间戳（到期后可重新参与智能/随机整理）
    is_locked       INTEGER NOT NULL DEFAULT 0, -- 1:永久锁定保护，不再进入智能/随机清理推荐
    deleted_at      INTEGER                 -- 非空表示已移入废纸篓/最近删除
);

-- AI 分析与质量评分表
CREATE TABLE IF NOT EXISTS asset_analysis (
    asset_id        INTEGER PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    aesthetic_score REAL,                   -- Vision 美学分 [-1, 1]
    overall_score   REAL,                   -- 综合可用评分 [0, 100]
    is_utility      INTEGER DEFAULT 0,      -- Vision 工具图标记
    blur_score      REAL,                   -- 拉普拉斯清晰度
    exposure_score  REAL,                   -- 曝光健康度
    has_face        INTEGER DEFAULT 0,
    face_quality    REAL,
    has_closed_eye  INTEGER DEFAULT 0,
    has_smile       INTEGER DEFAULT 0,
    has_barcode     INTEGER DEFAULT 0,
    feature_vec     BLOB,                   -- Vision FeaturePrint 768 维特征向量（f32 LE 字节流）
    top_labels      TEXT,                   -- JSON 数组，如 ["food", "indoor"]
    ocr_summary     TEXT,                   -- 截断后的 OCR 关键文本（前 240 字）
    ocr_text        TEXT,                   -- 完整 OCR 文本（上限 4000 字，供全文检索与复制）
    ocr_status      INTEGER NOT NULL DEFAULT 0, -- 0:未执行 1:已识别有字 2:已识别无字
    utility_category TEXT,                  -- 'expired_voucher' | 'qrcode' | 'document' | 'blurry' | 'long_or_web' | 'old_screenshot' | 'meme' | 'short_video'
    utility_reason  TEXT                    -- 命中废片规则或端侧大模型说明
);

-- 相似/重复分组表
CREATE TABLE IF NOT EXISTS asset_groups (
    group_id        INTEGER NOT NULL,
    asset_id        INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    group_type      TEXT NOT NULL,          -- 'exact' | 'cloud_dup' | 'similar' | 'burst' | 'raw_pair'
    best_score      REAL DEFAULT 0,         -- 组内优选综合分
    is_recommended  INTEGER DEFAULT 0,      -- 1 表示推荐保留
    reason_tags     TEXT DEFAULT '[]',      -- JSON 数组，如 ["最清晰", "无人闭眼"]
    PRIMARY KEY (group_id, asset_id)
);

-- 已授权扫描目录/数据源表
CREATE TABLE IF NOT EXISTS scan_sources (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    source_type     TEXT NOT NULL,          -- 'local' | 'photokit'
    path_or_id      TEXT NOT NULL UNIQUE,
    display_name    TEXT NOT NULL,
    source_role     TEXT NOT NULL DEFAULT 'daily', -- 'daily' 日常图库 | 'studio' 摄影目录
    last_scanned_at INTEGER,
    asset_count     INTEGER DEFAULT 0
);

-- 清理日志表（记录安全删除历史，便于统计与撤销）
CREATE TABLE IF NOT EXISTS cleanup_logs (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id        INTEGER,
    external_id     TEXT NOT NULL,
    filename        TEXT,
    source_type     TEXT NOT NULL,
    file_size       INTEGER NOT NULL,
    is_cloud_only   INTEGER DEFAULT 0,
    category        TEXT,
    cleaned_at      INTEGER NOT NULL
);

-- 应用设置键值表
CREATE TABLE IF NOT EXISTS app_settings (
    key             TEXT PRIMARY KEY,
    value           TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_assets_size ON assets(file_size);
CREATE INDEX IF NOT EXISTS idx_assets_taken_at ON assets(taken_at);
CREATE INDEX IF NOT EXISTS idx_assets_stage ON assets(scan_stage);
CREATE INDEX IF NOT EXISTS idx_assets_deleted ON assets(deleted_at);
CREATE INDEX IF NOT EXISTS idx_assets_phash ON assets(phash);
CREATE INDEX IF NOT EXISTS idx_assets_source_root ON assets(source_root);
CREATE INDEX IF NOT EXISTS idx_assets_folder ON assets(source_root, rel_dir);
CREATE INDEX IF NOT EXISTS idx_groups_type ON asset_groups(group_type);
CREATE INDEX IF NOT EXISTS idx_groups_asset ON asset_groups(asset_id, is_recommended);
CREATE INDEX IF NOT EXISTS idx_analysis_overall_score ON asset_analysis(overall_score);
CREATE INDEX IF NOT EXISTS idx_analysis_utility ON asset_analysis(utility_category) WHERE is_utility = 1;
CREATE INDEX IF NOT EXISTS idx_analysis_ocr_has_text ON asset_analysis(asset_id) WHERE ocr_status = 1;

-- 专业摄影选片：自动 1~5 星评分、废片标记、主题与光学指标
CREATE TABLE IF NOT EXISTS asset_culling (
    asset_id           INTEGER PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    photo_theme        TEXT NOT NULL DEFAULT 'general', -- portrait | landscape | animal | night | food | general
    ai_rating          INTEGER NOT NULL DEFAULT 0,      -- 0 未评 / 1..5 星
    user_rating        INTEGER,                         -- 手动覆盖星级（NULL 表示沿用 AI）
    pick_flag          INTEGER NOT NULL DEFAULT 0,      -- -1 废片 | 0 未标 | 1 留用
    pick_locked        INTEGER NOT NULL DEFAULT 0,      -- 0 由 AI 控制 | 1 用户手动标记（重跑 AI 时保留 pick_flag）
    quality_score      REAL,
    subject_sharpness  REAL,
    global_sharpness   REAL,
    highlight_clip_pct REAL,
    shadow_clip_pct    REAL,
    culling_reasons    TEXT NOT NULL DEFAULT '[]',
    xmp_synced_at      INTEGER,
    updated_at         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_culling_pick ON asset_culling(pick_flag, ai_rating);
CREATE INDEX IF NOT EXISTS idx_culling_theme ON asset_culling(photo_theme);

-- 人像与人物相册基础表
CREATE TABLE IF NOT EXISTS persons (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    name            TEXT NOT NULL DEFAULT '',
    cover_asset_id  INTEGER,
    face_count      INTEGER NOT NULL DEFAULT 0,
    hidden          INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL DEFAULT 0,
    updated_at      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS asset_faces (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id        INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    person_id       INTEGER REFERENCES persons(id) ON DELETE SET NULL,
    bbox_json       TEXT NOT NULL DEFAULT '{}',
    eye_sharpness   REAL,
    is_closed_eye   INTEGER NOT NULL DEFAULT 0,
    face_quality    REAL,
    embedding       BLOB
);
CREATE INDEX IF NOT EXISTS idx_asset_faces_asset ON asset_faces(asset_id);
CREATE INDEX IF NOT EXISTS idx_asset_faces_person ON asset_faces(person_id);

-- 内容标签独立于清理建议，一张照片可有多个标签。
CREATE TABLE IF NOT EXISTS asset_tags (
    asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (asset_id, tag)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS idx_tags_lookup ON asset_tags(tag, asset_id);

CREATE TRIGGER IF NOT EXISTS invalidate_replaced_photo
AFTER UPDATE OF file_size, mtime ON assets
WHEN OLD.file_size <> NEW.file_size OR OLD.mtime <> NEW.mtime
BEGIN
    DELETE FROM asset_tags WHERE asset_id = NEW.id;
    DELETE FROM asset_analysis WHERE asset_id = NEW.id;
    DELETE FROM asset_culling WHERE asset_id = NEW.id;
    -- 扫描中断时也不能继续展示已被替换的成员或缺少推荐保留项的旧组。
    DELETE FROM asset_groups WHERE group_id IN (
        SELECT group_id FROM asset_groups WHERE asset_id = NEW.id
    );
END;

-- SigLIP 向量与 Vision FeaturePrint 使用不同的向量空间。
CREATE TABLE IF NOT EXISTS semantic_vectors (
    asset_id INTEGER PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    embedding BLOB NOT NULL CHECK(length(embedding) = 1536),
    prompts TEXT NOT NULL,
    tags TEXT NOT NULL
);
CREATE TRIGGER IF NOT EXISTS invalidate_semantic_photo
AFTER UPDATE OF file_size, mtime, deleted_at ON assets
WHEN OLD.file_size <> NEW.file_size OR OLD.mtime <> NEW.mtime OR NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM semantic_vectors WHERE asset_id = NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS invalidate_semantic_snapshot
AFTER DELETE ON semantic_vectors
BEGIN
    DELETE FROM app_settings WHERE key='siglip_snapshot';
END;

CREATE TABLE IF NOT EXISTS ink_analysis (
    asset_id INTEGER PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
    tone TEXT NOT NULL,
    tone_version INTEGER NOT NULL DEFAULT 1,
    manual INTEGER
);
CREATE TRIGGER IF NOT EXISTS invalidate_ink
AFTER UPDATE OF file_size, mtime, deleted_at ON assets
WHEN OLD.file_size <> NEW.file_size OR OLD.mtime <> NEW.mtime OR NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM ink_analysis WHERE asset_id = NEW.id;
END;
-- 输出可位于尚未扫描的目录或 Photos 中，独立记录外部标识。
CREATE TABLE IF NOT EXISTS ink_outputs (
    target TEXT PRIMARY KEY, source TEXT NOT NULL, version TEXT NOT NULL, created INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS ink_source ON ink_outputs(source, version);

-- 个性化清理偏好反馈日志（删除前保存物理特征、动态标签与 768 维向量快照）
CREATE INDEX IF NOT EXISTS idx_assets_cooldown ON assets(deleted_at, is_locked, cooldown_until);
CREATE TABLE IF NOT EXISTS preference_feedback (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id        INTEGER,
    action          TEXT NOT NULL,          -- 'keep' | 'delete'
    source_view     TEXT NOT NULL DEFAULT 'swipe',
    dense_features  BLOB NOT NULL,          -- 18 维 f32 LE 物理特征快照
    sparse_labels   TEXT DEFAULT '[]',      -- Vision top_labels + asset_tags 动态词表
    vec_space       TEXT,                   -- 'siglip2' | 'vision_fp' | NULL
    vec_blob        BLOB,                   -- 768 维向量快照（避免删除触发器清空向量）
    created_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_pref_feedback_time ON preference_feedback(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_pref_feedback_action ON preference_feedback(action, created_at DESC);

-- 本地 OCR 与文件名全文检索（FTS5 trigram，支持中日韩无分词子串检索）
CREATE INDEX IF NOT EXISTS idx_analysis_ocr_status ON asset_analysis(ocr_status);
CREATE VIRTUAL TABLE IF NOT EXISTS assets_ocr_fts USING fts5(
    filename,
    ocr_text,
    tokenize='trigram case_sensitive 0'
);

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_ai
AFTER INSERT ON assets
WHEN NEW.deleted_at IS NULL AND TRIM(COALESCE(NEW.filename, '')) != ''
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = NEW.id;
    INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
    VALUES (NEW.id, COALESCE(NEW.filename, ''), '');
END;

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_au
AFTER UPDATE OF filename, deleted_at ON assets
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = OLD.id;
    INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
    SELECT NEW.id, COALESCE(NEW.filename, ''), COALESCE(an.ocr_text, '')
    FROM (SELECT 1)
    LEFT JOIN asset_analysis an ON an.asset_id = NEW.id
    WHERE NEW.deleted_at IS NULL
      AND (TRIM(COALESCE(NEW.filename, '')) != '' OR TRIM(COALESCE(an.ocr_text, '')) != '');
END;

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_ad
AFTER DELETE ON assets
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = OLD.id;
END;

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_an_ai
AFTER INSERT ON asset_analysis
WHEN TRIM(COALESCE(NEW.ocr_text, '')) != ''
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = NEW.asset_id;
    INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
    SELECT a.id, COALESCE(a.filename, ''), COALESCE(NEW.ocr_text, '')
    FROM assets a
    WHERE a.id = NEW.asset_id
      AND a.deleted_at IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_an_au
AFTER UPDATE OF ocr_text ON asset_analysis
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = NEW.asset_id;
    INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
    SELECT a.id, COALESCE(a.filename, ''), COALESCE(NEW.ocr_text, '')
    FROM assets a
    WHERE a.id = NEW.asset_id
      AND a.deleted_at IS NULL
      AND (TRIM(COALESCE(a.filename, '')) != '' OR TRIM(COALESCE(NEW.ocr_text, '')) != '');
END;

CREATE TRIGGER IF NOT EXISTS assets_ocr_fts_an_ad
AFTER DELETE ON asset_analysis
BEGIN
    DELETE FROM assets_ocr_fts WHERE rowid = OLD.asset_id;
    INSERT INTO assets_ocr_fts(rowid, filename, ocr_text)
    SELECT a.id, COALESCE(a.filename, ''), ''
    FROM assets a
    WHERE a.id = OLD.asset_id
      AND a.deleted_at IS NULL
      AND TRIM(COALESCE(a.filename, '')) != '';
END;
