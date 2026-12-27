use crate::db::repository::{
    MediaAssetDto, SUBTYPE_CAMERA, SUBTYPE_FAVORITE, SUBTYPE_LIVE_PHOTO, SUBTYPE_PHONE,
    SUBTYPE_SCREENSHOT, SUBTYPE_SCREEN_RECORDING,
};
use crate::engine::semantic;
use crate::state::AppState;
use chrono::{Datelike, Local, TimeZone};
use rusqlite::{params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub query: String,
    /// `"hybrid"` | `"ocr"` | `"semantic"`
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub source_root: Option<String>,
}

fn default_mode() -> String {
    "hybrid".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHitDto {
    pub asset: MediaAssetDto,
    pub score: f32,
    /// `"ocr"` | `"semantic"` | `"tag"` | `"filename"` | `"hybrid"` | `"filter"`
    pub match_source: String,
    pub matched_sources: Vec<String>,
    pub ocr_snippet: Option<String>,
    pub semantic_similarity: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponseDto {
    pub query: String,
    pub mode: String,
    pub hits: Vec<SearchHitDto>,
    pub total: usize,
    pub elapsed_ms: u64,
    pub parsed_filters: Vec<String>,
    pub semantic_available: bool,
    pub semantic_used: bool,
    pub ocr_indexed_count: i64,
    pub ocr_total_images: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrIndexStatusDto {
    pub total_images: i64,
    pub indexed_count: i64,
    pub with_text_count: i64,
    pub pending_local_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetOcrTextDto {
    pub asset_id: i64,
    pub text: Option<String>,
    pub status: i32,
    pub freshly_recognized: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ParsedQuery {
    pub clean_text: String,
    pub filters: Vec<String>,
    pub media_type: Option<String>,
    pub require_subtype: u32,
    pub taken_start: Option<i64>,
    pub taken_end: Option<i64>,
}

/// 轻量级中文/英文自然语言过滤词解析：提取时间与媒体类型，剩余文本交由 OCR / 语义检索。
pub fn parse_query(raw: &str) -> ParsedQuery {
    let mut parsed = ParsedQuery::default();
    let mut text = raw.trim().to_string();
    let now = Local::now();
    let now_ts = now.timestamp();

    // 1. 年份识别：支持 "2024年" / "2025年" / "今年" / "去年" / "前年"
    let current_year = now.year();
    let year_tokens = [
        ("今年", current_year),
        ("去年", current_year - 1),
        ("前年", current_year - 2),
    ];
    for (kw, yr) in year_tokens {
        if text.contains(kw) {
            if let (Some(s), Some(e)) = (
                Local.with_ymd_and_hms(yr, 1, 1, 0, 0, 0).single(),
                Local.with_ymd_and_hms(yr + 1, 1, 1, 0, 0, 0).single(),
            ) {
                parsed.taken_start = Some(s.timestamp());
                parsed.taken_end = Some(e.timestamp());
                parsed.filters.push(format!("{yr} 年"));
                text = text.replace(kw, " ");
                break;
            }
        }
    }
    if parsed.taken_start.is_none() {
        for yr in (2015..=current_year + 1).rev() {
            let pat = format!("{yr}年");
            if text.contains(&pat) {
                if let (Some(s), Some(e)) = (
                    Local.with_ymd_and_hms(yr, 1, 1, 0, 0, 0).single(),
                    Local.with_ymd_and_hms(yr + 1, 1, 1, 0, 0, 0).single(),
                ) {
                    parsed.taken_start = Some(s.timestamp());
                    parsed.taken_end = Some(e.timestamp());
                    parsed.filters.push(format!("{yr} 年"));
                    text = text.replace(&pat, " ");
                    break;
                }
            }
        }
    }

    if parsed.taken_start.is_none() {
        if text.contains("本周") || text.contains("这周") || text.contains("最近一周") {
            parsed.taken_start = Some(now_ts - 7 * 86400);
            parsed.filters.push("最近 7 天".into());
            for kw in ["最近一周", "本周", "这周"] {
                text = text.replace(kw, " ");
            }
        } else if text.contains("本月") || text.contains("这个月") || text.contains("最近一月") {
            parsed.taken_start = Some(now_ts - 30 * 86400);
            parsed.filters.push("最近 30 天".into());
            for kw in ["最近一月", "这个月", "本月"] {
                text = text.replace(kw, " ");
            }
        }
    }

    // 2. 媒体类型与子类型过滤词
    let subtype_rules: &[(&[&str], u32, Option<&str>, &str)] = &[
        (&["系统截图", "截图", "截屏"], SUBTYPE_SCREENSHOT, Some("image"), "仅截图"),
        (&["录屏", "屏幕录制"], SUBTYPE_SCREEN_RECORDING, Some("video"), "仅录屏"),
        (&["实况照片", "实况", "live photo", "livephoto"], SUBTYPE_LIVE_PHOTO, Some("image"), "实况照片"),
        (&["我收藏的", "收藏的", "收藏"], SUBTYPE_FAVORITE, None, "已收藏"),
        (&["相机拍的", "单反", "微单"], SUBTYPE_CAMERA, Some("image"), "相机拍摄"),
        (&["手机拍的"], SUBTYPE_PHONE, Some("image"), "手机拍摄"),
    ];
    let lower_check = text.to_lowercase();
    for (keywords, bit, mt, label) in subtype_rules {
        if keywords.iter().any(|k| lower_check.contains(k)) {
            parsed.require_subtype |= *bit;
            if parsed.media_type.is_none() {
                parsed.media_type = mt.map(str::to_string);
            }
            parsed.filters.push((*label).to_string());
            for k in *keywords {
                // 大小写不敏感移除中文/英文触发词
                text = remove_case_insensitive(&text, k);
            }
        }
    }
    if parsed.media_type.is_none() {
        if text.contains("视频") {
            parsed.media_type = Some("video".into());
            parsed.filters.push("仅视频".into());
            text = text.replace("视频", " ");
        }
    }

    // 清理常见口语连接词（仅当周围还有关键词时）
    let cleaned = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    parsed.clean_text = if cleaned.is_empty() && parsed.filters.is_empty() {
        raw.trim().to_string()
    } else {
        cleaned
    };
    parsed
}

fn remove_case_insensitive(input: &str, needle: &str) -> String {
    if needle.is_empty() {
        return input.to_string();
    }
    if needle.is_ascii() {
        // 使用 to_ascii_lowercase 保证字节长度与 UTF-8 字符边界与 input 严格 1:1（避免 'İ' 等展开字符 panic）
        let lower = input.to_ascii_lowercase();
        let needle_l = needle.to_ascii_lowercase();
        let mut out = String::with_capacity(input.len());
        let mut cursor = 0;
        while let Some(pos) = lower[cursor..].find(&needle_l) {
            out.push_str(&input[cursor..cursor + pos]);
            out.push(' ');
            cursor += pos + needle_l.len();
        }
        out.push_str(&input[cursor..]);
        out
    } else {
        input.replace(needle, " ")
    }
}

/// 静态中英文语义标签别名映射（严格对齐 `siglip.json` 与 `tags.rs` 真实标签词表）。
fn match_tag_aliases(query: &str) -> Vec<&'static str> {
    let q = query.to_lowercase();
    const MAP: &[(&[&str], &[&str])] = &[
        (&["cat"], &["猫", "猫咪", "小猫", "喵", "cat", "kitten"]),
        (&["dog"], &["狗", "狗狗", "小狗", "汪", "dog", "puppy"]),
        (&["cat", "dog", "animal"], &["宠物", "毛孩子", "动物", "pet", "animal"]),
        (&["food"], &["美食", "吃的", "食物", "餐厅", "外卖", "火锅", "烧烤", "甜品", "food", "meal"]),
        (&["drink"], &["咖啡", "奶茶", "饮品", "饮料", "酒", "coffee", "drink", "tea"]),
        (&["portrait", "people", "selfie", "group"], &["人像", "自拍", "合影", "合照", "人物", "portrait", "selfie", "people"]),
        (&["wedding"], &["婚礼", "婚纱", "wedding"]),
        (&["sea", "scenery"], &["海边", "沙滩", "大海", "海滩", "海景", "beach", "ocean", "sea"]),
        (&["sunset"], &["日落", "夕阳", "晚霞", "落日", "日出", "sunset", "sunrise"]),
        (&["mountain", "scenery"], &["山", "爬山", "雪山", "山景", "风景", "mountain", "hiking", "scenery"]),
        (&["night"], &["夜景", "夜晚", "霓虹", "夜拍", "night", "neon"]),
        (&["flower"], &["花", "花朵", "樱花", "郁金香", "玫瑰", "花卉", "flower", "blossom"]),
        (&["snow"], &["雪", "下雪", "雪景", "滑雪", "snow", "winter"]),
        (&["car"], &["汽车", "车", "开车", "自驾", "car", "vehicle"]),
        (&["building", "street"], &["建筑", "大楼", "城市", "街景", "街拍", "city", "architecture", "building", "street"]),
        (&["document"], &["文档", "合同", "证件", "资料", "document"]),
        (&["receipt"], &["发票", "账单", "票据", "收据", "小票", "receipt", "invoice"]),
        (&["qr"], &["二维码", "收款码", "付款码", "qr"]),
        (&["chat"], &["聊天", "微信", "对话", "消息", "chat"]),
        (&["payment"], &["支付", "付款", "转账", "payment"]),
        (&["shopping"], &["购物", "订单", "淘宝", "京东", "电商", "快递", "shopping"]),
        (&["code"], &["代码", "编程", "程序", "code"]),
        (&["slides"], &["ppt", "幻灯片", "演示文稿", "slides"]),
        (&["board"], &["白板", "黑板", "board"]),
        (&["chart"], &["图表", "折线图", "柱状图", "chart"]),
        (&["meme", "sticker"], &["表情包", "斗图", "梗图", "贴纸", "meme", "sticker"]),
        (&["anime", "comic", "illustration"], &["二次元", "动漫", "漫画", "插画", "anime", "comic", "illustration"]),
        (&["game", "gameScore"], &["游戏", "战绩", "game"]),
        (&["bird"], &["鸟", "小鸟", "鹦鹉", "bird"]),
        (&["sky"], &["天空", "蓝天", "白云", "云朵", "sky", "cloud"]),
        (&["sports"], &["运动", "跑步", "健身", "球赛", "sports"]),
    ];
    let mut tags: Vec<&'static str> = Vec::new();
    let mut seen: HashSet<&'static str> = HashSet::new();
    for (targets, aliases) in MAP {
        if aliases.iter().any(|a| q.contains(a)) {
            for &tag in *targets {
                if seen.insert(tag) {
                    tags.push(tag);
                }
            }
        }
    }
    tags
}

fn append_asset_filters(
    clauses: &mut Vec<String>,
    bind_values: &mut Vec<Value>,
    effective_media_type: Option<&str>,
    parsed: &ParsedQuery,
    source_root: Option<&str>,
) {
    if let Some(mt) = effective_media_type {
        if mt == "screenshot" {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Integer(SUBTYPE_SCREENSHOT as i64));
            clauses.push(format!("(COALESCE(a.media_subtypes, 0) & ?{p}) = ?{p}"));
        } else {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Text(mt.to_string()));
            clauses.push(format!("a.media_type = ?{p}"));
        }
    }
    if parsed.require_subtype != 0 {
        let p = bind_values.len() + 1;
        bind_values.push(Value::Integer(parsed.require_subtype as i64));
        clauses.push(format!("(COALESCE(a.media_subtypes, 0) & ?{p}) = ?{p}"));
    }
    if let Some(start) = parsed.taken_start {
        let p = bind_values.len() + 1;
        bind_values.push(Value::Integer(start));
        clauses.push(format!("COALESCE(a.taken_at, a.mtime) >= ?{p}"));
    }
    if let Some(end) = parsed.taken_end {
        let p = bind_values.len() + 1;
        bind_values.push(Value::Integer(end));
        clauses.push(format!("COALESCE(a.taken_at, a.mtime) < ?{p}"));
    }
    if let Some(root) = source_root {
        if !root.is_empty() {
            let p = bind_values.len() + 1;
            bind_values.push(Value::Text(root.to_string()));
            clauses.push(format!("COALESCE(a.source_root, '') = ?{p}"));
        }
    }
}

/// 从完整 OCR 文本中提取包含关键词的上下文片段（约 80 字符；安全处理所有 Unicode 展开字符）。
pub fn extract_ocr_snippet(ocr_text: &str, terms: &[String]) -> Option<String> {
    let trimmed = ocr_text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let compact: String = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let chars: Vec<char> = compact.chars().collect();
    // 构造逐字符小写化并记录对应的原始字符索引，防止 'İ' 等 1->N 小写展开引发越界 panic
    let mut lower_chars: Vec<char> = Vec::with_capacity(chars.len());
    let mut lower_to_orig: Vec<usize> = Vec::with_capacity(chars.len());
    for (orig_idx, &ch) in chars.iter().enumerate() {
        for lc in ch.to_lowercase() {
            lower_chars.push(lc);
            lower_to_orig.push(orig_idx);
        }
    }

    for term in terms {
        let t_chars: Vec<char> = term.to_lowercase().chars().collect();
        if t_chars.is_empty() || t_chars.len() > lower_chars.len() {
            continue;
        }
        if let Some(match_pos) = lower_chars
            .windows(t_chars.len())
            .position(|w| w == t_chars.as_slice())
        {
            let orig_start = lower_to_orig[match_pos];
            let orig_end = lower_to_orig[match_pos + t_chars.len() - 1] + 1;
            let start = orig_start.saturating_sub(24);
            let end = (orig_end + 48).min(chars.len());
            let mut snippet: String = chars[start..end].iter().collect();
            if start > 0 {
                snippet = format!("…{snippet}");
            }
            if end < chars.len() {
                snippet.push('…');
            }
            return Some(snippet);
        }
    }
    let fallback: String = chars.iter().take(72).collect();
    if chars.len() > 72 {
        Some(format!("{fallback}…"))
    } else {
        Some(fallback)
    }
}

fn escape_fts5_term(term: &str) -> String {
    let cleaned = term.replace('"', "\"\"");
    format!("\"{cleaned}\"")
}

/// 主入口：执行本地混合检索（OCR 全文 + 文件名 + 标签别名 + SigLIP 2 跨塔语义）。
pub fn hybrid_search(state: &AppState, req: &SearchRequest) -> Result<SearchResponseDto, String> {
    let started = Instant::now();
    let raw_query = req.query.trim();
    let mode = match req.mode.as_str() {
        "ocr" | "semantic" => req.mode.clone(),
        _ => "hybrid".to_string(),
    };
    let limit = req.limit.unwrap_or(120).clamp(10, 300);

    let (ocr_total_images, ocr_indexed_count, _, _) = state.db.get_ocr_index_counts()?;
    let semantic_available = semantic::text::is_semantic_search_ready(state)?;

    if raw_query.is_empty() {
        return Ok(SearchResponseDto {
            query: String::new(),
            mode,
            hits: Vec::new(),
            total: 0,
            elapsed_ms: started.elapsed().as_millis() as u64,
            parsed_filters: Vec::new(),
            semantic_available,
            semantic_used: false,
            ocr_indexed_count,
            ocr_total_images,
        });
    }

    let parsed = parse_query(raw_query);
    let effective_media_type = req
        .media_type
        .clone()
        .filter(|s| !s.is_empty() && s != "all")
        .or_else(|| parsed.media_type.clone());

    let terms: Vec<String> = parsed
        .clean_text
        .split_whitespace()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    // 纯结构化过滤词查询（如 "2025年 截图"、"收藏的 视频"）：直接按条件 SQL 返回
    let has_structured_filter = !parsed.filters.is_empty()
        || effective_media_type.is_some()
        || parsed.require_subtype != 0
        || parsed.taken_start.is_some()
        || parsed.taken_end.is_some()
        || req.source_root.as_deref().is_some_and(|s| !s.is_empty());

    if terms.is_empty() && has_structured_filter {
        let mut clauses = vec!["a.deleted_at IS NULL".to_string()];
        let mut binds: Vec<Value> = Vec::new();
        append_asset_filters(
            &mut clauses,
            &mut binds,
            effective_media_type.as_deref(),
            &parsed,
            req.source_root.as_deref(),
        );
        let lim_p = binds.len() + 1;
        binds.push(Value::Integer(limit as i64));
        let sql = format!(
            "SELECT a.id FROM assets a
             WHERE {}
             ORDER BY COALESCE(a.taken_at, a.mtime) DESC, a.id DESC
             LIMIT ?{lim_p}",
            clauses.join(" AND ")
        );
        let ids: Vec<i64> = state.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map(params_from_iter(binds.iter()), |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })?;
        let assets = state.db.query_assets_by_ids(&ids)?;
        let asset_map: HashMap<i64, MediaAssetDto> = assets.into_iter().map(|a| (a.id, a)).collect();
        let hits: Vec<SearchHitDto> = ids
            .into_iter()
            .enumerate()
            .filter_map(|(idx, id)| {
                let asset = asset_map.get(&id)?.clone();
                Some(SearchHitDto {
                    asset,
                    score: 1.0 / (1.0 + idx as f32),
                    match_source: "filter".to_string(),
                    matched_sources: vec!["filter".to_string()],
                    ocr_snippet: None,
                    semantic_similarity: None,
                })
            })
            .collect();
        let total = hits.len();
        return Ok(SearchResponseDto {
            query: raw_query.to_string(),
            mode,
            hits,
            total,
            elapsed_ms: started.elapsed().as_millis() as u64,
            parsed_filters: parsed.filters,
            semantic_available,
            semantic_used: false,
            ocr_indexed_count,
            ocr_total_images,
        });
    }

    // 1. OCR & 文件名召回通道（结构化过滤条件与全部短词条件下推到 SQL）
    let mut ocr_ranks: HashMap<i64, (usize, String, bool)> = HashMap::new(); // id -> (rank, ocr_text, hit_in_ocr)
    if mode != "semantic" && !terms.is_empty() {
        let all_ge_3 = terms.iter().all(|t| t.chars().count() >= 3);
        let ocr_rows: Vec<(i64, String, String)> = state.db.with_read_conn(|conn| {
            if all_ge_3 {
                let match_expr = terms
                    .iter()
                    .map(|t| escape_fts5_term(t))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                let mut clauses = vec![
                    "a.deleted_at IS NULL".to_string(),
                    "assets_ocr_fts MATCH ?1".to_string(),
                ];
                let mut binds: Vec<Value> = vec![Value::Text(match_expr)];
                append_asset_filters(
                    &mut clauses,
                    &mut binds,
                    effective_media_type.as_deref(),
                    &parsed,
                    req.source_root.as_deref(),
                );
                let sql = format!(
                    "SELECT f.rowid, COALESCE(f.filename, ''), COALESCE(f.ocr_text, '')
                     FROM assets_ocr_fts f
                     JOIN assets a ON a.id = f.rowid
                     WHERE {}
                     ORDER BY bm25(assets_ocr_fts, 1.0, 2.5)
                     LIMIT 240",
                    clauses.join(" AND ")
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt
                    .query_map(params_from_iter(binds.iter()), |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows)
            } else {
                // 1~2 字中文短词：先走 ocr_status = 1 稀疏部分索引（跳过 85%+ 无字图）再与文件名匹配并集
                let mut ocr_clauses = vec![
                    "a.deleted_at IS NULL".to_string(),
                    "an.ocr_status = 1".to_string(),
                ];
                let mut ocr_binds: Vec<Value> = Vec::new();
                for term in &terms {
                    let p = ocr_binds.len() + 1;
                    ocr_binds.push(Value::Text(term.to_lowercase()));
                    ocr_clauses.push(format!(
                        "INSTR(LOWER(COALESCE(an.ocr_text, an.ocr_summary, '')), ?{p}) > 0"
                    ));
                }
                append_asset_filters(
                    &mut ocr_clauses,
                    &mut ocr_binds,
                    effective_media_type.as_deref(),
                    &parsed,
                    req.source_root.as_deref(),
                );
                let ocr_sql = format!(
                    "SELECT a.id, COALESCE(a.filename, ''), COALESCE(an.ocr_text, an.ocr_summary, ''), COALESCE(a.taken_at, a.mtime) AS ts
                     FROM asset_analysis an
                     JOIN assets a ON a.id = an.asset_id
                     WHERE {}
                     ORDER BY ts DESC
                     LIMIT 240",
                    ocr_clauses.join(" AND ")
                );
                let mut stmt = conn.prepare(&ocr_sql)?;
                let mut rows: Vec<(i64, String, String)> = stmt
                    .query_map(params_from_iter(ocr_binds.iter()), |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;

                if rows.len() < 240 {
                    let remain = (240 - rows.len()) as i64;
                    let mut fn_clauses = vec!["a.deleted_at IS NULL".to_string()];
                    let mut fn_binds: Vec<Value> = Vec::new();
                    for term in &terms {
                        let p = fn_binds.len() + 1;
                        fn_binds.push(Value::Text(term.to_lowercase()));
                        fn_clauses.push(format!("INSTR(LOWER(a.filename), ?{p}) > 0"));
                    }
                    append_asset_filters(
                        &mut fn_clauses,
                        &mut fn_binds,
                        effective_media_type.as_deref(),
                        &parsed,
                        req.source_root.as_deref(),
                    );
                    let lim_p = fn_binds.len() + 1;
                    fn_binds.push(Value::Integer(remain));
                    let fn_sql = format!(
                        "SELECT a.id, COALESCE(a.filename, ''), ''
                         FROM assets a
                         WHERE {}
                         ORDER BY COALESCE(a.taken_at, a.mtime) DESC
                         LIMIT ?{lim_p}",
                        fn_clauses.join(" AND ")
                    );
                    let mut fn_stmt = conn.prepare(&fn_sql)?;
                    let fn_rows = fn_stmt
                        .query_map(params_from_iter(fn_binds.iter()), |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                        })?
                        .collect::<rusqlite::Result<Vec<_>>>()?;
                    let mut seen: HashSet<i64> = rows.iter().map(|r| r.0).collect();
                    for r in fn_rows {
                        if seen.insert(r.0) {
                            rows.push(r);
                        }
                    }
                }
                Ok(rows)
            }
        })?;

        for (idx, (id, _fname, ocr_text)) in ocr_rows.into_iter().enumerate() {
            let ocr_l = ocr_text.to_lowercase();
            let hit_in_ocr = terms.iter().any(|t| ocr_l.contains(&t.to_lowercase()));
            ocr_ranks.insert(id, (idx + 1, ocr_text, hit_in_ocr));
        }
    }

    // 2. 标签别名召回通道（零额外模型，补强语义检索；结构化过滤下推 SQL）
    let mut tag_ranks: HashMap<i64, usize> = HashMap::new();
    if mode != "ocr" {
        let matched_tags = match_tag_aliases(&parsed.clean_text);
        if !matched_tags.is_empty() {
            let tags_json = serde_json::to_string(&matched_tags).unwrap_or_else(|_| "[]".into());
            let mut clauses = vec![
                "a.deleted_at IS NULL".to_string(),
                "t.tag IN (SELECT value FROM json_each(?1))".to_string(),
            ];
            let mut binds: Vec<Value> = vec![Value::Text(tags_json)];
            append_asset_filters(
                &mut clauses,
                &mut binds,
                effective_media_type.as_deref(),
                &parsed,
                req.source_root.as_deref(),
            );
            let sql = format!(
                "SELECT t.asset_id
                 FROM asset_tags t
                 JOIN assets a ON a.id = t.asset_id
                 WHERE {}
                 GROUP BY t.asset_id
                 ORDER BY COUNT(*) DESC, COALESCE(a.taken_at, a.mtime) DESC
                 LIMIT 240",
                clauses.join(" AND ")
            );
            let tag_ids: Vec<i64> = state.db.with_conn(|conn| {
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt
                    .query_map(params_from_iter(binds.iter()), |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(rows)
            })?;
            for (idx, id) in tag_ids.into_iter().enumerate() {
                tag_ranks.insert(id, idx + 1);
            }
        }
    }

    // 3. SigLIP 2 跨塔文本语义召回通道
    let mut semantic_ranks: HashMap<i64, (usize, f32)> = HashMap::new();
    let mut semantic_used = false;
    if mode != "ocr" && semantic_available && !parsed.clean_text.is_empty() {
        match semantic::text::encode_query(state, &parsed.clean_text) {
            Ok(Some(query_vec)) => {
                semantic_used = true;
                match semantic::search_by_vector(state, &query_vec, 200) {
                    Ok(hits) => {
                        for (idx, (id, sim)) in hits.into_iter().enumerate() {
                            semantic_ranks.insert(id, (idx + 1, sim));
                        }
                    }
                    Err(err) => {
                        if mode == "semantic" {
                            return Err(err);
                        }
                        tracing::warn!("语义向量检索失败，已降级保留文字/标签结果: {err}");
                    }
                }
            }
            Ok(None) => {}
            Err(err) => {
                if mode == "semantic" {
                    return Err(err);
                }
                tracing::warn!("文本向量编码失败，已降级保留文字/标签结果: {err}");
            }
        }
    }

    // 4. 加权 RRF 融合排序
    let mut all_ids: HashSet<i64> = HashSet::new();
    all_ids.extend(ocr_ranks.keys().copied());
    all_ids.extend(tag_ranks.keys().copied());
    all_ids.extend(semantic_ranks.keys().copied());

    if all_ids.is_empty() {
        return Ok(SearchResponseDto {
            query: raw_query.to_string(),
            mode,
            hits: Vec::new(),
            total: 0,
            elapsed_ms: started.elapsed().as_millis() as u64,
            parsed_filters: parsed.filters,
            semantic_available,
            semantic_used,
            ocr_indexed_count,
            ocr_total_images,
        });
    }

    let mut ranked: Vec<(i64, f32)> = all_ids
        .into_iter()
        .map(|id| {
            let mut score = 0.0f32;
            if let Some(&(rank, _, hit_in_ocr)) = ocr_ranks.get(&id) {
                let weight = if hit_in_ocr { 1.45 } else { 0.85 };
                score += weight / (40.0 + rank as f32);
            }
            if let Some(&(rank, sim)) = semantic_ranks.get(&id) {
                score += (1.15 + sim.max(0.0)) / (45.0 + rank as f32);
            }
            if let Some(&rank) = tag_ranks.get(&id) {
                score += 0.65 / (60.0 + rank as f32);
            }
            (id, score)
        })
        .collect();

    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    // 多取一些候选，以便应用时间/媒体类型/来源过滤后仍足够
    let candidate_ids: Vec<i64> = ranked.iter().take(limit * 3).map(|(id, _)| *id).collect();
    let score_map: HashMap<i64, f32> = ranked.into_iter().collect();

    let assets = state.db.query_assets_by_ids(&candidate_ids)?;
    let asset_map: HashMap<i64, MediaAssetDto> = assets.into_iter().map(|a| (a.id, a)).collect();

    let mut hits: Vec<SearchHitDto> = Vec::with_capacity(limit);
    for id in candidate_ids {
        let Some(asset) = asset_map.get(&id) else {
            continue;
        };
        // 应用结构化过滤条件
        if let Some(ref mt) = effective_media_type {
            if mt == "screenshot" {
                if (asset.media_subtypes & SUBTYPE_SCREENSHOT) == 0 {
                    continue;
                }
            } else if asset.media_type != *mt {
                continue;
            }
        }
        if parsed.require_subtype != 0
            && (asset.media_subtypes & parsed.require_subtype) != parsed.require_subtype
        {
            continue;
        }
        if let Some(start) = parsed.taken_start {
            if asset.taken_at < start {
                continue;
            }
        }
        if let Some(end) = parsed.taken_end {
            if asset.taken_at >= end {
                continue;
            }
        }
        if let Some(ref root) = req.source_root {
            if !root.is_empty() && asset.source_root != *root {
                continue;
            }
        }

        let mut matched_sources = Vec::new();
        let mut ocr_snippet = None;
        if let Some((_, ocr_text, hit_in_ocr)) = ocr_ranks.get(&id) {
            if *hit_in_ocr {
                matched_sources.push("ocr".to_string());
                ocr_snippet = extract_ocr_snippet(ocr_text, &terms);
            } else {
                matched_sources.push("filename".to_string());
            }
        }
        let semantic_similarity = semantic_ranks.get(&id).map(|(_, sim)| *sim);
        if semantic_similarity.is_some() {
            matched_sources.push("semantic".to_string());
        }
        if tag_ranks.contains_key(&id) {
            matched_sources.push("tag".to_string());
        }

        let match_source = if matched_sources.len() >= 2 {
            "hybrid".to_string()
        } else {
            matched_sources
                .first()
                .cloned()
                .unwrap_or_else(|| "ocr".to_string())
        };

        hits.push(SearchHitDto {
            asset: asset.clone(),
            score: *score_map.get(&id).unwrap_or(&0.0),
            match_source,
            matched_sources,
            ocr_snippet,
            semantic_similarity,
        });
        if hits.len() >= limit {
            break;
        }
    }

    let total = hits.len();
    Ok(SearchResponseDto {
        query: raw_query.to_string(),
        mode,
        hits,
        total,
        elapsed_ms: started.elapsed().as_millis() as u64,
        parsed_filters: parsed.filters,
        semantic_available,
        semantic_used,
        ocr_indexed_count,
        ocr_total_images,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn parse_query_extracts_year_and_screenshot_filter() {
        let p = parse_query("2025年 截图 顺丰快递");
        assert!(p.taken_start.is_some());
        assert!(p.taken_end.is_some());
        assert_ne!(p.require_subtype & SUBTYPE_SCREENSHOT, 0);
        assert_eq!(p.clean_text, "顺丰快递");
        assert!(p.filters.iter().any(|f| f.contains("2025")));
        assert!(p.filters.iter().any(|f| f == "仅截图"));

        let pure = parse_query("2025年 截图");
        assert_eq!(pure.clean_text, "");
        assert!(pure.taken_start.is_some());
        assert_ne!(pure.require_subtype & SUBTYPE_SCREENSHOT, 0);
    }

    #[test]
    fn hybrid_search_finds_ocr_fts5_and_short_chinese_terms() {
        let temp = std::env::temp_dir().join(format!("kuro-search-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let db = Database::open(&temp.join("test.db")).expect("open db");
        let state = AppState::new(db, temp.join("thumbs"));

        state
            .db
            .with_conn(|conn| {
                conn.execute(
                    &format!(
                        "INSERT INTO assets (id, source_type, external_id, filename, format_ext, media_type, file_size, mtime, taken_at, media_subtypes)
                         VALUES (1, 'local', '/tmp/a.png', 'IMG_0001.PNG', 'png', 'image', 1000, 1700000000, 1700000000, {shot}),
                                (2, 'local', '/tmp/b.jpg', 'IMG_0002.JPG', 'jpg', 'image', 2000, 1700000100, 1700000100, 0),
                                (3, 'local', '/tmp/c.jpg', 'VacationTokyo.JPG', 'jpg', 'image', 3000, 1738000000, 1738000000, {shot_fav})",
                        shot = SUBTYPE_SCREENSHOT,
                        shot_fav = SUBTYPE_SCREENSHOT | SUBTYPE_FAVORITE
                    ),
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        state
            .db
            .upsert_asset_ocr_text(1, Some("顺丰速运 取件码 4-2-1088 电子发票金额 128.00"))
            .unwrap();
        state
            .db
            .upsert_asset_ocr_text(2, Some("Wi-Fi 密码 KuroBox2026"))
            .unwrap();

        // 3+ 字走 FTS5 trigram
        let res_fts = hybrid_search(
            &state,
            &SearchRequest {
                query: "顺丰速运".into(),
                mode: "hybrid".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert_eq!(res_fts.hits.len(), 1);
        assert_eq!(res_fts.hits[0].asset.id, 1);
        assert_eq!(res_fts.hits[0].match_source, "ocr");
        assert!(res_fts.hits[0]
            .ocr_snippet
            .as_deref()
            .unwrap_or("")
            .contains("顺丰速运"));

        // 新增资产无 OCR 也能通过 FTS5 触发器按 3+ 字文件名命中，删除后同步清理
        let res_fname = hybrid_search(
            &state,
            &SearchRequest {
                query: "VacationTokyo".into(),
                mode: "hybrid".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert_eq!(res_fname.hits.len(), 1);
        assert_eq!(res_fname.hits[0].asset.id, 3);

        // 2 字短词走 INSTR 回退，多词 AND 过滤
        let res_short = hybrid_search(
            &state,
            &SearchRequest {
                query: "密码".into(),
                mode: "ocr".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert_eq!(res_short.hits.len(), 1);
        assert_eq!(res_short.hits[0].asset.id, 2);

        let res_multi_short = hybrid_search(
            &state,
            &SearchRequest {
                query: "顺丰 发票".into(),
                mode: "ocr".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert_eq!(res_multi_short.hits.len(), 1);
        assert_eq!(res_multi_short.hits[0].asset.id, 1);

        // 纯过滤词 + 多子类型 AND 语义（asset 1 仅截图，asset 3 截图+收藏）
        let res_filter = hybrid_search(
            &state,
            &SearchRequest {
                query: "收藏 截图".into(),
                mode: "hybrid".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert_eq!(res_filter.hits.len(), 1);
        assert_eq!(res_filter.hits[0].asset.id, 3);
        assert_eq!(res_filter.hits[0].match_source, "filter");

        // 删除资产后 FTS5 触发器同步移除，不再命中
        state
            .db
            .with_conn(|conn| {
                conn.execute("DELETE FROM assets WHERE id = 3", [])?;
                Ok(())
            })
            .unwrap();
        let res_after_del = hybrid_search(
            &state,
            &SearchRequest {
                query: "VacationTokyo".into(),
                mode: "hybrid".into(),
                limit: Some(20),
                media_type: None,
                source_root: None,
            },
        )
        .unwrap();
        assert!(res_after_del.hits.is_empty());

        let _ = std::fs::remove_dir_all(&temp);
    }
}
