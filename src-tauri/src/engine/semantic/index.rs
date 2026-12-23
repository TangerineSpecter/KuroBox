use super::{progress, DIM, MODEL};
use crate::state::AppState;
use half::f16;
use std::{fs, sync::atomic::Ordering};
use tauri::AppHandle;
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

pub fn unpack(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(2)
        .map(|p| f16::from_le_bytes([p[0], p[1]]).to_f32())
        .collect()
}

fn new_index() -> Result<Index, String> {
    Index::new(&IndexOptions {
        dimensions: DIM,
        metric: MetricKind::Cos,
        quantization: ScalarKind::F16,
        ..Default::default()
    })
    .map_err(|e| e.to_string())
}

const KEY: &str = "siglip_snapshot";
const NAME: &str = "photos.usearch";

pub fn clear(state: &AppState) -> Result<(), String> {
    state.db.set_setting(KEY, "")?;
    for file in [NAME, "photos.tmp"] {
        match fs::remove_file(state.model_dir.join(file)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}

// SQLite 为原始向量存储。仅追加时继续使用原图索引，删除或替换由触发器使快照失效。
pub fn sync(state: &AppState, app: Option<&AppHandle>) -> Result<(), String> {
    let total: usize = state.db.with_conn(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM semantic_vectors WHERE model=?1",
            [MODEL],
            |r| r.get(0),
        )
    })?;
    if total == 0 {
        return clear(state);
    }
    let target = state.model_dir.join(NAME);
    let mut index = new_index()?;
    let version = state.db.get_setting(KEY)?;
    let reuse = version.as_deref() == Some(MODEL) && target.is_file();
    if reuse && index.view(&target.to_string_lossy()).is_ok() && index.size() == total {
        return Ok(());
    }
    if reuse {
        index = new_index()?;
    }
    if reuse && index.load(&target.to_string_lossy()).is_err() {
        index = new_index()?
    }

    index.reserve(total).map_err(|e| e.to_string())?;
    let mut cursor = 0i64;
    while !state.scan_cancel.load(Ordering::Relaxed) {
        let batch=state.db.with_conn(|c|{
            let mut stmt=c.prepare("SELECT asset_id,embedding FROM semantic_vectors WHERE model=?1 AND asset_id>?2 ORDER BY asset_id LIMIT 128")?;
            let rows=stmt.query_map((MODEL,cursor),|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Vec<u8>>(1)?)))?;
            rows.collect::<Result<Vec<_>,_>>()
        })?;
        if batch.is_empty() {
            break;
        }
        for (id, blob) in batch {
            cursor = id;
            if !index.contains(id as u64) {
                index
                    .add(id as u64, &unpack(&blob))
                    .map_err(|e| e.to_string())?;
            }
        }
        progress(state, app, "构建语义索引", index.size(), total);
    }
    if state.scan_cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let tmp = state.model_dir.join("photos.tmp");
    index
        .save(&tmp.to_string_lossy())
        .map_err(|e| e.to_string())?;
    fs::rename(tmp, target).map_err(|e| e.to_string())?;
    state.db.set_setting(KEY, MODEL)
}

pub fn open_view(state: &AppState) -> Result<Option<Index>, String> {
    let has_vectors: bool = state.db.with_conn(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM semantic_vectors WHERE model=?1)",
            [MODEL],
            |r| r.get(0),
        )
    })?;
    if !has_vectors {
        return Ok(None);
    }
    let path = state.model_dir.join(NAME);
    if !path.is_file() {
        sync(state, None)?;
    }
    if !path.is_file() {
        return Ok(None);
    }
    let index = new_index()?;
    index
        .view(&path.to_string_lossy())
        .map_err(|e| e.to_string())?;
    Ok(Some(index))
}

pub fn search_in_view(
    index: &Index,
    id: i64,
    limit: usize,
    max_distance: f32,
) -> Result<Vec<(i64, f32)>, String> {
    let mut query = vec![0f32; DIM];
    if index
        .get(id as u64, &mut query)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Ok(Vec::new());
    }
    let result = index
        .search(&query, limit.saturating_add(1).max(2))
        .map_err(|e| e.to_string())?;
    let mut hits: Vec<(i64, f32)> = result
        .keys
        .into_iter()
        .zip(result.distances)
        .filter(|(k, d)| *k != id as u64 && *d <= max_distance)
        .map(|(k, d)| (k as i64, (1.0 - d).clamp(0.0, 1.0)))
        .collect();
    hits.sort_by(|a, b| b.1.total_cmp(&a.1));
    hits.truncate(limit);
    Ok(hits)
}

pub fn neighbors_with_scores(
    state: &AppState,
    id: i64,
    limit: usize,
    max_distance: f32,
) -> Result<Vec<(i64, f32)>, String> {
    let exists: bool = state.db.with_conn(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM semantic_vectors WHERE asset_id=?1 AND model=?2)",
            (id, MODEL),
            |r| r.get(0),
        )
    })?;
    if !exists {
        return Err("这张照片尚未完成增强分类".into());
    }
    let Some(index) = open_view(state)? else {
        return Err("请先在偏好设置中完成增强分类".into());
    };
    let mut query = vec![0f32; DIM];
    if index
        .get(id as u64, &mut query)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("这张照片尚未建立语义索引".into());
    }
    let result = index
        .search(&query, limit.saturating_add(1).max(2))
        .map_err(|e| e.to_string())?;
    let mut hits: Vec<(i64, f32)> = result
        .keys
        .into_iter()
        .zip(result.distances)
        .filter(|(k, d)| *k != id as u64 && *d <= max_distance)
        .map(|(k, d)| (k as i64, (1.0 - d).clamp(0.0, 1.0)))
        .collect();
    hits.sort_by(|a, b| b.1.total_cmp(&a.1));
    hits.truncate(limit);
    Ok(hits)
}

pub fn neighbors(state: &AppState, id: i64) -> Result<Vec<i64>, String> {
    Ok(neighbors_with_scores(state, id, 24, 0.25)?
        .into_iter()
        .map(|(k, _)| k)
        .collect())
}

/// 使用外部 L2 归一化文本查询向量在现有 photos.usearch 中做跨塔检索，返回 `(asset_id, cosine_similarity)`。
pub fn search_by_vector(
    state: &AppState,
    query: &[f32],
    limit: usize,
) -> Result<Vec<(i64, f32)>, String> {
    if query.len() != DIM {
        return Err(format!("invalid query vector dimension: {}", query.len()));
    }
    let Some(index) = open_view(state)? else {
        return Ok(Vec::new());
    };
    let fetch_k = limit.saturating_mul(2).max(160).min(index.size().max(1));
    let result = index
        .search(query, fetch_k)
        .map_err(|e| e.to_string())?;
    if result.keys.is_empty() {
        return Ok(Vec::new());
    }
    let mut scored: Vec<(i64, f32)> = result
        .keys
        .into_iter()
        .zip(result.distances)
        .map(|(k, d)| (k as i64, (1.0 - d).clamp(-1.0, 1.0)))
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));

    let best = scored[0].1;
    let p50 = scored[scored.len() / 2].1;
    let min_floor = 0.085f32;
    let mut filtered: Vec<(i64, f32)> = scored
        .iter()
        .copied()
        .filter(|(_, sim)| *sim >= min_floor && *sim >= best - 0.045 && *sim >= p50 + 0.020)
        .take(limit)
        .collect();
    if filtered.is_empty() && best >= min_floor {
        filtered = scored
            .into_iter()
            .filter(|(_, sim)| *sim >= min_floor)
            .take(limit.min(20).max(1))
            .collect();
    }
    Ok(filtered)
}
