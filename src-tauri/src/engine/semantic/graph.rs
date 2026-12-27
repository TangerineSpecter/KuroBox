use super::{index, MODEL, PROMPTS};
use crate::{
    db::repository::MediaAssetDto,
    state::AppState,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNodeDto {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub tag_key: Option<String>,
    pub asset_id: Option<i64>,
    pub count: usize,
    pub total_bytes: i64,
    pub hop: u8,
    pub cover_thumb_url: Option<String>,
    pub asset: Option<MediaAssetDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdgeDto {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub weight: f32,
    pub co_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticGraphDto {
    pub mode: String,
    pub focus_id: String,
    pub focus_label: String,
    pub vectorized_count: usize,
    pub total_images: usize,
    pub active_concepts: usize,
    pub nodes: Vec<GraphNodeDto>,
    pub edges: Vec<GraphEdgeDto>,
}

static TAG_META: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let raw: serde_json::Value =
        serde_json::from_str(include_str!("../../../../src/types/siglip.json"))
            .unwrap_or_else(|_| serde_json::json!({}));
    raw.as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| {
                    v.as_array()
                        .and_then(|arr| arr.first())
                        .and_then(|x| x.as_str())
                        .map(|label| (k.clone(), label.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
});

fn tag_label(key: &str) -> String {
    TAG_META
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

fn prompt_vector(key: &str) -> Option<&'static [f32]> {
    PROMPTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, vec)| vec.as_slice())
}

fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    crate::engine::preference::dot_simd(a, b)
}

fn count_library_vectors(state: &AppState) -> Result<(usize, usize), String> {
    state.db.with_read_conn(|c| {
        c.query_row(
            "SELECT COUNT(v.asset_id), COUNT(*)
             FROM assets a
             LEFT JOIN semantic_vectors v ON v.asset_id = a.id AND v.model = ?1
             WHERE a.deleted_at IS NULL AND a.media_type = 'image'",
            [MODEL],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

fn load_assets_map(state: &AppState, ids: &[i64]) -> Result<HashMap<i64, MediaAssetDto>, String> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let items = state.db.query_assets_by_ids(ids)?;
    Ok(items.into_iter().map(|a| (a.id, a)).collect())
}

fn load_embeddings_map(state: &AppState, ids: &[i64]) -> Result<HashMap<i64, Vec<f32>>, String> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut map = HashMap::with_capacity(ids.len());
    let json_ids = serde_json::to_string(ids).map_err(|e| e.to_string())?;
    state.db.with_read_conn(|c| {
        let mut stmt = c.prepare(
            "SELECT asset_id, embedding
             FROM semantic_vectors
             WHERE model = ?1 AND asset_id IN (SELECT value FROM json_each(?2))",
        )?;
        let rows = stmt.query_map((MODEL, &json_ids), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        for row in rows {
            let (id, blob) = row?;
            map.insert(id, index::unpack(&blob));
        }
        Ok(())
    })?;
    Ok(map)
}

fn add_photo_similarity_edges(
    photo_ids: &[i64],
    embeddings: &HashMap<i64, Vec<f32>>,
    min_sim: f32,
    top_per_node: usize,
    edge_set: &mut HashSet<(String, String, String)>,
    edges: &mut Vec<GraphEdgeDto>,
) {
    let n = photo_ids.len();
    let mut per_node: Vec<Vec<(i64, f32)>> = vec![Vec::new(); n];
    // 仅计算上三角 (j > i) 并用 SIMD 点积，计算量减半
    for i in 0..n {
        let id_a = photo_ids[i];
        let Some(vec_a) = embeddings.get(&id_a) else {
            continue;
        };
        for j in (i + 1)..n {
            let id_b = photo_ids[j];
            let Some(vec_b) = embeddings.get(&id_b) else {
                continue;
            };
            let sim = dot_f32(vec_a, vec_b).clamp(0.0, 1.0);
            if sim >= min_sim {
                per_node[i].push((id_b, sim));
                per_node[j].push((id_a, sim));
            }
        }
    }
    for (i, mut peers) in per_node.into_iter().enumerate() {
        let id_a = photo_ids[i];
        peers.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (id_b, sim) in peers.into_iter().take(top_per_node) {
            let (lo, hi) = if id_a < id_b { (id_a, id_b) } else { (id_b, id_a) };
            let src = format!("photo:{lo}");
            let dst = format!("photo:{hi}");
            if edge_set.insert((src.clone(), dst.clone(), "photo_photo".into())) {
                edges.push(GraphEdgeDto {
                    source: src,
                    target: dst,
                    kind: "photo_photo".into(),
                    weight: sim,
                    co_count: 0,
                });
            }
        }
    }
}

fn finalize_graph(
    nodes: Vec<GraphNodeDto>,
    edges: Vec<GraphEdgeDto>,
) -> (Vec<GraphNodeDto>, Vec<GraphEdgeDto>) {
    let valid_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let clean_edges = edges
        .into_iter()
        .filter(|e| {
            e.source != e.target
                && valid_ids.contains(e.source.as_str())
                && valid_ids.contains(e.target.as_str())
        })
        .collect();
    (nodes, clean_edges)
}

pub fn build_overview_graph(
    state: &AppState,
    sample_per_concept: Option<usize>,
    max_photos: Option<usize>,
    only_unreviewed: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let (vectorized_count, total_images) = count_library_vectors(state)?;
    let sample_limit = sample_per_concept.unwrap_or(2).clamp(1, 6);
    let photo_cap = max_photos.unwrap_or(64).min(140);
    let unreviewed_only = only_unreviewed.unwrap_or(false);

    #[derive(Default)]
    struct ConceptBucket {
        count: usize,
        total_bytes: i64,
        // (score_priority, asset_id)
        candidates: Vec<(f64, i64)>,
    }

    let mut buckets: HashMap<String, ConceptBucket> = HashMap::new();
    let mut co_counts: HashMap<(String, String), usize> = HashMap::new();

    state.db.with_read_conn(|c| {
        let mut stmt = c.prepare(
            "SELECT a.id, a.file_size, COALESCE(an.overall_score, 0.0), v.tags
             FROM semantic_vectors v
             JOIN assets a ON a.id = v.asset_id
             LEFT JOIN asset_analysis an ON an.asset_id = a.id
             WHERE v.model = ?1
               AND a.deleted_at IS NULL
               AND a.media_type = 'image'
               AND (?2 = 0 OR a.reviewed = 0)",
        )?;
        let rows = stmt.query_map((MODEL, if unreviewed_only { 1 } else { 0 }), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;

        let keep_cap = sample_limit.max(6);
        for row in rows {
            let (id, file_size, overall_score, tags_json) = row?;
            let parsed: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let mut valid_tags: Vec<String> = Vec::new();
            for tag in parsed {
                if TAG_META.contains_key(&tag) && !valid_tags.contains(&tag) {
                    valid_tags.push(tag);
                }
            }
            if valid_tags.is_empty() {
                continue;
            }
            let bridge_bonus = if valid_tags.len() > 1 {
                (valid_tags.len() - 1) as f64 * 12.0
            } else {
                0.0
            };
            let priority = overall_score + bridge_bonus;
            for tag in &valid_tags {
                let entry = buckets.entry(tag.clone()).or_default();
                entry.count += 1;
                entry.total_bytes += file_size;
                // 在线维护 Top-keep_cap，避免存储与全排序数万条候选
                if entry.candidates.len() < keep_cap
                    || entry
                        .candidates
                        .last()
                        .is_some_and(|&(lp, lid)| (priority, id) > (lp, lid))
                {
                    let pos = entry
                        .candidates
                        .partition_point(|&(p, cid)| (p, cid) > (priority, id));
                    entry.candidates.insert(pos, (priority, id));
                    if entry.candidates.len() > keep_cap {
                        entry.candidates.pop();
                    }
                }
            }
            for i in 0..valid_tags.len() {
                for j in (i + 1)..valid_tags.len() {
                    let (a, b) = if valid_tags[i] < valid_tags[j] {
                        (valid_tags[i].clone(), valid_tags[j].clone())
                    } else {
                        (valid_tags[j].clone(), valid_tags[i].clone())
                    };
                    *co_counts.entry((a, b)).or_insert(0) += 1;
                }
            }
        }
        Ok(())
    })?;

    let mut concept_keys: Vec<String> = buckets.keys().cloned().collect();
    concept_keys.sort_by(|a, b| {
        buckets[b]
            .count
            .cmp(&buckets[a].count)
            .then_with(|| a.cmp(b))
    });
    let active_concepts = concept_keys.len();

    if concept_keys.is_empty() {
        return Ok(SemanticGraphDto {
            mode: "overview".into(),
            focus_id: "overview".into(),
            focus_label: "全景星图".into(),
            vectorized_count,
            total_images,
            active_concepts: 0,
            nodes: Vec::new(),
            edges: Vec::new(),
        });
    }

    for key in &concept_keys {
        if let Some(bucket) = buckets.get_mut(key) {
            bucket
                .candidates
                .sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        }
    }

    // 为每个概念选定代表封面，同时轮询采样代表照片节点
    let mut cover_ids: HashMap<String, i64> = HashMap::new();
    for key in &concept_keys {
        if let Some((_, first_id)) = buckets.get(key).and_then(|b| b.candidates.first()) {
            cover_ids.insert(key.clone(), *first_id);
        }
    }

    let mut sampled_photo_ids: Vec<i64> = Vec::new();
    let mut sampled_set: HashSet<i64> = HashSet::new();
    let mut concept_samples: HashMap<String, Vec<i64>> = HashMap::new();
    if photo_cap > 0 {
        for round in 0..sample_limit {
            if sampled_photo_ids.len() >= photo_cap {
                break;
            }
            for key in &concept_keys {
                if sampled_photo_ids.len() >= photo_cap {
                    break;
                }
                let Some(bucket) = buckets.get(key) else {
                    continue;
                };
                if let Some(&(_, candidate_id)) = bucket.candidates.get(round) {
                    concept_samples
                        .entry(key.clone())
                        .or_default()
                        .push(candidate_id);
                    if sampled_set.insert(candidate_id) {
                        sampled_photo_ids.push(candidate_id);
                    }
                } else if let Some(&(_, fallback_id)) = bucket
                    .candidates
                    .iter()
                    .find(|(_, cid)| !sampled_set.contains(cid))
                {
                    concept_samples
                        .entry(key.clone())
                        .or_default()
                        .push(fallback_id);
                    if sampled_set.insert(fallback_id) {
                        sampled_photo_ids.push(fallback_id);
                    }
                }
            }
        }
    }

    let mut hydrate_ids = sampled_photo_ids.clone();
    for cid in cover_ids.values() {
        if !sampled_set.contains(cid) {
            hydrate_ids.push(*cid);
        }
    }
    hydrate_ids.sort_unstable();
    hydrate_ids.dedup();

    let assets_map = load_assets_map(state, &hydrate_ids)?;
    let embeddings = load_embeddings_map(state, &sampled_photo_ids)?;

    let mut nodes: Vec<GraphNodeDto> = Vec::new();
    let mut edges: Vec<GraphEdgeDto> = Vec::new();
    let mut edge_set: HashSet<(String, String, String)> = HashSet::new();

    for key in &concept_keys {
        let bucket = &buckets[key];
        let cover_thumb_url = cover_ids
            .get(key)
            .and_then(|cid| assets_map.get(cid))
            .map(|a| a.thumb_url.clone());
        nodes.push(GraphNodeDto {
            id: format!("concept:{key}"),
            kind: "concept".into(),
            label: tag_label(key),
            tag_key: Some(key.clone()),
            asset_id: None,
            count: bucket.count,
            total_bytes: bucket.total_bytes,
            hop: 0,
            cover_thumb_url,
            asset: None,
        });
    }

    // 概念间关系边：融合共现比率与 SigLIP Prompt 向量余弦相似度
    for i in 0..concept_keys.len() {
        let k_a = &concept_keys[i];
        let mut ranked_peers: Vec<(usize, f32, usize)> = Vec::new();
        for (j, k_b) in concept_keys.iter().enumerate() {
            if i == j {
                continue;
            }
            let pair = if k_a < k_b {
                (k_a.clone(), k_b.clone())
            } else {
                (k_b.clone(), k_a.clone())
            };
            let co = co_counts.get(&pair).copied().unwrap_or(0);
            let min_cnt = buckets[k_a].count.min(buckets[k_b].count).max(1) as f32;
            let co_ratio = (co as f32 / min_cnt).clamp(0.0, 1.0);
            let prompt_sim = match (prompt_vector(k_a), prompt_vector(k_b)) {
                (Some(va), Some(vb)) => dot_f32(va, vb).clamp(0.0, 1.0),
                _ => 0.0,
            };
            if co >= 2 || prompt_sim >= 0.45 {
                let score = (co_ratio * 0.55 + prompt_sim * 0.45).clamp(0.25, 0.99);
                ranked_peers.push((j, score, co));
            }
        }
        ranked_peers.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (j, weight, co) in ranked_peers.into_iter().take(3) {
            let k_b = &concept_keys[j];
            let (lo, hi) = if k_a < k_b {
                (k_a.as_str(), k_b.as_str())
            } else {
                (k_b.as_str(), k_a.as_str())
            };
            let src = format!("concept:{lo}");
            let dst = format!("concept:{hi}");
            if edge_set.insert((src.clone(), dst.clone(), "concept_concept".into())) {
                edges.push(GraphEdgeDto {
                    source: src,
                    target: dst,
                    kind: "concept_concept".into(),
                    weight,
                    co_count: co,
                });
            }
        }
    }

    // 代表照片节点与所属概念连线（若某张代表照片同时带有多个概念标签，全部挂接形成桥梁）
    for &pid in &sampled_photo_ids {
        let Some(asset) = assets_map.get(&pid) else {
            continue;
        };
        let photo_node_id = format!("photo:{pid}");
        nodes.push(GraphNodeDto {
            id: photo_node_id.clone(),
            kind: "photo".into(),
            label: asset.filename.clone(),
            tag_key: None,
            asset_id: Some(pid),
            count: 1,
            total_bytes: asset.file_size,
            hop: 1,
            cover_thumb_url: Some(asset.thumb_url.clone()),
            asset: Some(asset.clone()),
        });
        let mut linked_any = false;
        for tag in &asset.content_tags {
            if buckets.contains_key(tag) {
                let c_id = format!("concept:{tag}");
                if edge_set.insert((c_id.clone(), photo_node_id.clone(), "concept_photo".into())) {
                    edges.push(GraphEdgeDto {
                        source: c_id,
                        target: photo_node_id.clone(),
                        kind: "concept_photo".into(),
                        weight: 0.72,
                        co_count: 1,
                    });
                    linked_any = true;
                }
            }
        }
        if !linked_any {
            if let Some((tag, _)) = concept_samples
                .iter()
                .find(|(_, list)| list.contains(&pid))
            {
                let c_id = format!("concept:{tag}");
                if edge_set.insert((c_id.clone(), photo_node_id.clone(), "concept_photo".into())) {
                    edges.push(GraphEdgeDto {
                        source: c_id,
                        target: photo_node_id,
                        kind: "concept_photo".into(),
                        weight: 0.70,
                        co_count: 1,
                    });
                }
            }
        }
    }

    add_photo_similarity_edges(
        &sampled_photo_ids,
        &embeddings,
        0.78,
        2,
        &mut edge_set,
        &mut edges,
    );

    let (nodes, edges) = finalize_graph(nodes, edges);
    Ok(SemanticGraphDto {
        mode: "overview".into(),
        focus_id: "overview".into(),
        focus_label: "全景星图".into(),
        vectorized_count,
        total_images,
        active_concepts,
        nodes,
        edges,
    })
}

pub fn build_topic_graph(
    state: &AppState,
    tag: &str,
    limit: Option<usize>,
    min_similarity: Option<f32>,
    only_unreviewed: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let (vectorized_count, total_images) = count_library_vectors(state)?;
    let cap = limit.unwrap_or(60).clamp(12, 120);
    let sim_threshold = min_similarity.unwrap_or(0.76).clamp(0.55, 0.96);
    let unreviewed_only = only_unreviewed.unwrap_or(false);

    let mut candidate_ids: Vec<i64> = Vec::new();
    let mut related_counts: HashMap<String, (usize, i64)> = HashMap::new();
    let (total_topic_count, total_topic_bytes, active_concepts): (usize, i64, usize) =
        state.db.with_read_conn(|c| {
            // 优先走 asset_tags(tag, asset_id) 索引一次性统计与采样，避免 3 次 json_each 全表扫描
            let (cnt, bytes): (i64, i64) = c.query_row(
                "SELECT COUNT(*), COALESCE(SUM(a.file_size), 0)
                 FROM asset_tags t
                 JOIN semantic_vectors v ON v.asset_id = t.asset_id AND v.model = ?1
                 JOIN assets a ON a.id = t.asset_id
                 WHERE t.tag = ?3
                   AND a.deleted_at IS NULL
                   AND a.media_type = 'image'
                   AND (?2 = 0 OR a.reviewed = 0)",
                (MODEL, if unreviewed_only { 1 } else { 0 }, tag),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let concepts: usize = c
                .query_row(
                    "SELECT COUNT(DISTINCT t.tag)
                     FROM asset_tags t
                     JOIN semantic_vectors v ON v.asset_id = t.asset_id AND v.model = ?1
                     JOIN assets a ON a.id = t.asset_id
                     WHERE a.deleted_at IS NULL AND a.media_type = 'image'
                       AND t.tag NOT IN ('phone', 'camera', 'raw')",
                    [MODEL],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let mut stmt = c.prepare(
                "SELECT a.id, a.file_size, v.tags
                 FROM asset_tags t
                 JOIN semantic_vectors v ON v.asset_id = t.asset_id AND v.model = ?1
                 JOIN assets a ON a.id = t.asset_id
                 LEFT JOIN asset_analysis an ON an.asset_id = a.id
                 WHERE t.tag = ?3
                   AND a.deleted_at IS NULL
                   AND a.media_type = 'image'
                   AND (?2 = 0 OR a.reviewed = 0)
                 ORDER BY COALESCE(an.overall_score, 0.0) DESC, COALESCE(a.taken_at, a.mtime) DESC, a.id DESC
                 LIMIT ?4",
            )?;
            let rows = stmt.query_map(
                (MODEL, if unreviewed_only { 1 } else { 0 }, tag, cap as i64),
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )?;
            for row in rows {
                let (id, file_size, tags_json) = row?;
                candidate_ids.push(id);
                let parsed: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                for other in parsed {
                    if other != tag && TAG_META.contains_key(&other) {
                        let entry = related_counts.entry(other).or_insert((0, 0));
                        entry.0 += 1;
                        entry.1 += file_size;
                    }
                }
            }
            Ok((cnt.max(0) as usize, bytes, concepts))
        })?;

    let assets_map = load_assets_map(state, &candidate_ids)?;
    let embeddings = load_embeddings_map(state, &candidate_ids)?;

    let mut related_tags: Vec<(String, usize, i64)> = related_counts
        .into_iter()
        .map(|(k, (cnt, bytes))| (k, cnt, bytes))
        .collect();
    related_tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    related_tags.truncate(6);

    let center_id = format!("concept:{tag}");
    let focus_label = tag_label(tag);
    let cover_thumb = candidate_ids
        .first()
        .and_then(|id| assets_map.get(id))
        .map(|a| a.thumb_url.clone());

    let mut nodes: Vec<GraphNodeDto> = vec![GraphNodeDto {
        id: center_id.clone(),
        kind: "concept".into(),
        label: focus_label.clone(),
        tag_key: Some(tag.to_string()),
        asset_id: None,
        count: total_topic_count,
        total_bytes: total_topic_bytes,
        hop: 0,
        cover_thumb_url: cover_thumb,
        asset: None,
    }];

    let related_tag_set: HashSet<String> =
        related_tags.iter().map(|(k, _, _)| k.clone()).collect();
    let mut edges: Vec<GraphEdgeDto> = Vec::new();
    let mut edge_set: HashSet<(String, String, String)> = HashSet::new();

    for (rel_key, co_cnt, bytes) in related_tags {
        let rel_node_id = format!("concept:{rel_key}");
        nodes.push(GraphNodeDto {
            id: rel_node_id.clone(),
            kind: "concept".into(),
            label: tag_label(&rel_key),
            tag_key: Some(rel_key.clone()),
            asset_id: None,
            count: co_cnt,
            total_bytes: bytes,
            hop: 2,
            cover_thumb_url: None,
            asset: None,
        });
        let co_ratio = (co_cnt as f32 / candidate_ids.len().max(1) as f32).clamp(0.0, 1.0);
        let prompt_sim = match (prompt_vector(tag), prompt_vector(&rel_key)) {
            (Some(va), Some(vb)) => dot_f32(va, vb).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let weight = (co_ratio * 0.6 + prompt_sim * 0.4).clamp(0.3, 0.96);
        let (lo, hi) = if center_id < rel_node_id {
            (center_id.clone(), rel_node_id)
        } else {
            (rel_node_id, center_id.clone())
        };
        if edge_set.insert((lo.clone(), hi.clone(), "concept_concept".into())) {
            edges.push(GraphEdgeDto {
                source: lo,
                target: hi,
                kind: "concept_concept".into(),
                weight,
                co_count: co_cnt,
            });
        }
    }

    for &pid in &candidate_ids {
        let Some(asset) = assets_map.get(&pid) else {
            continue;
        };
        let photo_id = format!("photo:{pid}");
        nodes.push(GraphNodeDto {
            id: photo_id.clone(),
            kind: "photo".into(),
            label: asset.filename.clone(),
            tag_key: None,
            asset_id: Some(pid),
            count: 1,
            total_bytes: asset.file_size,
            hop: 1,
            cover_thumb_url: Some(asset.thumb_url.clone()),
            asset: Some(asset.clone()),
        });
        if edge_set.insert((center_id.clone(), photo_id.clone(), "concept_photo".into())) {
            edges.push(GraphEdgeDto {
                source: center_id.clone(),
                target: photo_id.clone(),
                kind: "concept_photo".into(),
                weight: 0.80,
                co_count: 1,
            });
        }
        for other_tag in &asset.content_tags {
            if other_tag != tag && related_tag_set.contains(other_tag) {
                let rel_id = format!("concept:{other_tag}");
                if edge_set.insert((rel_id.clone(), photo_id.clone(), "concept_photo".into())) {
                    edges.push(GraphEdgeDto {
                        source: rel_id,
                        target: photo_id.clone(),
                        kind: "concept_photo".into(),
                        weight: 0.68,
                        co_count: 1,
                    });
                }
            }
        }
    }

    add_photo_similarity_edges(
        &candidate_ids,
        &embeddings,
        sim_threshold,
        3,
        &mut edge_set,
        &mut edges,
    );

    let (nodes, edges) = finalize_graph(nodes, edges);
    Ok(SemanticGraphDto {
        mode: "topic".into(),
        focus_id: center_id,
        focus_label,
        vectorized_count,
        total_images,
        active_concepts,
        nodes,
        edges,
    })
}

pub fn build_photo_graph(
    state: &AppState,
    asset_id: i64,
    depth: Option<u8>,
    limit: Option<usize>,
    min_similarity: Option<f32>,
    include_concepts: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let (vectorized_count, total_images) = count_library_vectors(state)?;
    let depth = depth.unwrap_or(2).clamp(1, 2);
    let max_nodes = limit.unwrap_or(56).clamp(16, 100);
    let sim_threshold = min_similarity.unwrap_or(0.72).clamp(0.50, 0.96);
    let max_dist = (1.0 - sim_threshold).clamp(0.04, 0.50);
    let with_concepts = include_concepts.unwrap_or(true);

    let exists: bool = state.db.with_conn(|c| {
        c.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM semantic_vectors v
                JOIN assets a ON a.id = v.asset_id
                WHERE v.asset_id = ?1 AND v.model = ?2 AND a.deleted_at IS NULL
            )",
            (asset_id, MODEL),
            |r| r.get(0),
        )
    })?;
    if !exists {
        return Err("这张照片尚未完成增强分类或已被移出图库".into());
    }

    let Some(view) = index::open_view(state)? else {
        return Err("请先在偏好设置中完成增强分类".into());
    };

    let mut hop_map: HashMap<i64, u8> = HashMap::new();
    let mut ordered_photo_ids: Vec<i64> = Vec::new();
    let mut discovery_edges: Vec<(i64, i64, f32)> = Vec::new();

    hop_map.insert(asset_id, 0);
    ordered_photo_ids.push(asset_id);

    let k1 = (max_nodes / 2).clamp(10, 24);
    let hop1_hits = index::search_in_view(&view, asset_id, k1, max_dist)?;
    for &(peer_id, sim) in &hop1_hits {
        if ordered_photo_ids.len() >= max_nodes {
            break;
        }
        if !hop_map.contains_key(&peer_id) {
            hop_map.insert(peer_id, 1);
            ordered_photo_ids.push(peer_id);
        }
        discovery_edges.push((asset_id, peer_id, sim));
    }

    if depth >= 2 && ordered_photo_ids.len() < max_nodes {
        for &(hop1_id, _) in hop1_hits.iter().take(6) {
            if ordered_photo_ids.len() >= max_nodes {
                break;
            }
            let hop2_hits = index::search_in_view(&view, hop1_id, 6, max_dist)?;
            for (peer_id, sim) in hop2_hits {
                if ordered_photo_ids.len() >= max_nodes {
                    break;
                }
                if !hop_map.contains_key(&peer_id) {
                    hop_map.insert(peer_id, 2);
                    ordered_photo_ids.push(peer_id);
                }
                discovery_edges.push((hop1_id, peer_id, sim));
            }
        }
    }

    let assets_map = load_assets_map(state, &ordered_photo_ids)?;
    let valid_photo_ids: Vec<i64> = ordered_photo_ids
        .into_iter()
        .filter(|id| assets_map.contains_key(id))
        .collect();
    let Some(center_asset) = assets_map.get(&asset_id) else {
        return Err("未能加载该照片信息".into());
    };
    let embeddings = load_embeddings_map(state, &valid_photo_ids)?;

    let mut nodes: Vec<GraphNodeDto> = Vec::with_capacity(valid_photo_ids.len() + 6);
    let mut edges: Vec<GraphEdgeDto> = Vec::new();
    let mut edge_set: HashSet<(String, String, String)> = HashSet::new();
    let mut tag_freq: HashMap<String, (usize, i64)> = HashMap::new();

    for &pid in &valid_photo_ids {
        let asset = &assets_map[&pid];
        let hop = hop_map.get(&pid).copied().unwrap_or(1);
        nodes.push(GraphNodeDto {
            id: format!("photo:{pid}"),
            kind: "photo".into(),
            label: asset.filename.clone(),
            tag_key: None,
            asset_id: Some(pid),
            count: 1,
            total_bytes: asset.file_size,
            hop,
            cover_thumb_url: Some(asset.thumb_url.clone()),
            asset: Some(asset.clone()),
        });
        if with_concepts {
            for tag in &asset.content_tags {
                if TAG_META.contains_key(tag) {
                    let entry = tag_freq.entry(tag.clone()).or_insert((0, 0));
                    entry.0 += if pid == asset_id { 3 } else { 1 };
                    entry.1 += asset.file_size;
                }
            }
        }
    }

    for (a, b, sim) in discovery_edges {
        if !assets_map.contains_key(&a) || !assets_map.contains_key(&b) || a == b {
            continue;
        }
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        let src = format!("photo:{lo}");
        let dst = format!("photo:{hi}");
        if edge_set.insert((src.clone(), dst.clone(), "photo_photo".into())) {
            edges.push(GraphEdgeDto {
                source: src,
                target: dst,
                kind: "photo_photo".into(),
                weight: sim,
                co_count: 0,
            });
        }
    }

    add_photo_similarity_edges(
        &valid_photo_ids,
        &embeddings,
        sim_threshold,
        3,
        &mut edge_set,
        &mut edges,
    );

    if with_concepts {
        let mut top_tags: Vec<(String, usize, i64)> = tag_freq
            .into_iter()
            .filter(|(k, (cnt, _))| *cnt >= 2 || center_asset.content_tags.contains(k))
            .map(|(k, (cnt, bytes))| (k, cnt, bytes))
            .collect();
        top_tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        top_tags.truncate(6);

        let top_tag_set: HashSet<String> = top_tags.iter().map(|(k, _, _)| k.clone()).collect();
        for (tag_key, cnt, bytes) in top_tags {
            let cid = format!("concept:{tag_key}");
            nodes.push(GraphNodeDto {
                id: cid,
                kind: "concept".into(),
                label: tag_label(&tag_key),
                tag_key: Some(tag_key),
                asset_id: None,
                count: cnt,
                total_bytes: bytes,
                hop: 1,
                cover_thumb_url: None,
                asset: None,
            });
        }
        for &pid in &valid_photo_ids {
            let asset = &assets_map[&pid];
            let pid_str = format!("photo:{pid}");
            for tag in &asset.content_tags {
                if top_tag_set.contains(tag) {
                    let cid = format!("concept:{tag}");
                    if edge_set.insert((cid.clone(), pid_str.clone(), "concept_photo".into())) {
                        edges.push(GraphEdgeDto {
                            source: cid,
                            target: pid_str.clone(),
                            kind: "concept_photo".into(),
                            weight: if pid == asset_id { 0.85 } else { 0.65 },
                            co_count: 1,
                        });
                    }
                }
            }
        }
    }

    let (nodes, edges) = finalize_graph(nodes, edges);
    Ok(SemanticGraphDto {
        mode: "photo".into(),
        focus_id: format!("photo:{asset_id}"),
        focus_label: center_asset.filename.clone(),
        vectorized_count,
        total_images,
        active_concepts: TAG_META.len(),
        nodes,
        edges,
    })
}

pub fn pick_random_seed(state: &AppState, only_unreviewed: Option<bool>) -> Result<Option<i64>, String> {
    let unreviewed_only = only_unreviewed.unwrap_or(false);
    state.db.with_conn(|c| {
        let mut stmt = c.prepare(
            "SELECT a.id
             FROM semantic_vectors v
             JOIN assets a ON a.id = v.asset_id
             WHERE v.model = ?1
               AND a.deleted_at IS NULL
               AND a.media_type = 'image'
               AND (?2 = 0 OR a.reviewed = 0)
             ORDER BY CASE WHEN v.tags <> '[]' THEN 0 ELSE 1 END, RANDOM()
             LIMIT 1",
        )?;
        let mut rows = stmt.query((MODEL, if unreviewed_only { 1 } else { 0 }))?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    })
}

#[tauri::command]
pub async fn semantic_graph_overview(
    state: State<'_, AppState>,
    sample_per_concept: Option<usize>,
    max_photos: Option<usize>,
    only_unreviewed: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        build_overview_graph(&state, sample_per_concept, max_photos, only_unreviewed)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn semantic_graph_topic(
    state: State<'_, AppState>,
    tag: String,
    limit: Option<usize>,
    min_similarity: Option<f32>,
    only_unreviewed: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        build_topic_graph(&state, &tag, limit, min_similarity, only_unreviewed)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn semantic_graph_photo(
    state: State<'_, AppState>,
    asset_id: i64,
    depth: Option<u8>,
    limit: Option<usize>,
    min_similarity: Option<f32>,
    include_concepts: Option<bool>,
) -> Result<SemanticGraphDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        build_photo_graph(&state, asset_id, depth, limit, min_similarity, include_concepts)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn semantic_graph_random_seed(
    state: State<'_, AppState>,
    only_unreviewed: Option<bool>,
) -> Result<Option<i64>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || pick_random_seed(&state, only_unreviewed))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use half::f16;
    use std::fs;
    use std::path::Path;

    fn vec_to_blob(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|x| f16::from_f32(*x).to_le_bytes()).collect()
    }

    fn blend_unit(a: &[f32], b: &[f32], ratio_b: f32) -> Vec<f32> {
        let mut out: Vec<f32> = a
            .iter()
            .zip(b)
            .map(|(x, y)| x * (1.0 - ratio_b) + y * ratio_b)
            .collect();
        let norm = out.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        for x in &mut out {
            *x /= norm;
        }
        out
    }

    fn setup_state(name: &str) -> (AppState, std::path::PathBuf) {
        let temp = std::env::temp_dir().join(format!("kuro-graph-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let state = AppState::new(
            Database::open(Path::new(":memory:")).unwrap(),
            temp.join("thumbs"),
        );
        fs::create_dir_all(&state.model_dir).unwrap();
        (state, temp)
    }

    fn seed_photo(
        state: &AppState,
        id: i64,
        filename: &str,
        tags: &[&str],
        vec: &[f32],
        deleted: bool,
    ) {
        let tags_json = serde_json::to_string(tags).unwrap();
        let blob = vec_to_blob(vec);
        let deleted_at: Option<i64> = if deleted { Some(1_700_000_000) } else { None };
        state
            .db
            .with_conn(|c| {
                c.execute(
                    "INSERT INTO assets(id, source_type, external_id, filename, format_ext, media_type, file_size, mtime, width, height, deleted_at)
                     VALUES (?1, 'local', ?2, ?3, 'jpg', 'image', 204800, 1700000000, 1200, 900, ?4)",
                    (id, format!("/tmp/{filename}"), filename, deleted_at),
                )?;
                c.execute(
                    "INSERT INTO semantic_vectors(asset_id, model, embedding, prompts, tags)
                     VALUES (?1, ?2, ?3, 'v1', ?4)",
                    (id, MODEL, blob, tags_json),
                )?;
                for t in tags {
                    c.execute(
                        "INSERT OR IGNORE INTO asset_tags(asset_id, tag) VALUES (?1, ?2)",
                        (id, *t),
                    )?;
                }
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn empty_library_returns_safe_overview_and_none_seed() {
        let (state, temp) = setup_state("empty");
        let overview = build_overview_graph(&state, None, None, None).unwrap();
        assert_eq!(overview.vectorized_count, 0);
        assert!(overview.nodes.is_empty());
        assert!(overview.edges.is_empty());
        assert_eq!(pick_random_seed(&state, None).unwrap(), None);
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn overview_topic_and_photo_graphs_build_valid_links() {
        let (state, temp) = setup_state("full");
        let v_cat = &PROMPTS.iter().find(|(k, _)| *k == "cat").unwrap().1;
        let v_food = &PROMPTS.iter().find(|(k, _)| *k == "food").unwrap().1;
        let v_scenery = &PROMPTS.iter().find(|(k, _)| *k == "scenery").unwrap().1;

        seed_photo(&state, 1, "cat_1.jpg", &["cat", "food"], &blend_unit(v_cat, v_food, 0.12), false);
        seed_photo(&state, 2, "cat_2.jpg", &["cat", "food"], &blend_unit(v_cat, v_food, 0.18), false);
        seed_photo(&state, 3, "cat_3.jpg", &["cat"], &blend_unit(v_cat, v_scenery, 0.08), false);
        seed_photo(&state, 4, "food_1.jpg", &["food"], v_food, false);
        seed_photo(&state, 5, "scenery_1.jpg", &["scenery"], v_scenery, false);
        // 已删除照片不应出现于图谱节点或造成悬空边
        seed_photo(&state, 6, "deleted_cat.jpg", &["cat"], v_cat, true);

        index::sync(&state, None).unwrap();

        let overview = build_overview_graph(&state, Some(2), Some(20), None).unwrap();
        assert_eq!(overview.vectorized_count, 5);
        assert_eq!(overview.active_concepts, 3);
        assert!(overview.nodes.iter().any(|n| n.id == "concept:cat" && n.count == 3));
        assert!(overview.nodes.iter().all(|n| n.asset_id != Some(6)));
        assert!(overview
            .edges
            .iter()
            .any(|e| e.kind == "concept_concept" && ((e.source == "concept:cat" && e.target == "concept:food") || (e.source == "concept:food" && e.target == "concept:cat"))));
        let valid_ids: HashSet<&str> = overview.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(overview
            .edges
            .iter()
            .all(|e| valid_ids.contains(e.source.as_str()) && valid_ids.contains(e.target.as_str())));

        let topic = build_topic_graph(&state, "cat", Some(20), Some(0.65), None).unwrap();
        assert_eq!(topic.focus_id, "concept:cat");
        assert!(topic.nodes.iter().any(|n| n.id == "photo:1"));
        assert!(topic.nodes.iter().any(|n| n.id == "concept:food" && n.hop == 2));
        assert!(topic.nodes.iter().all(|n| n.asset_id != Some(6)));

        let photo = build_photo_graph(&state, 1, Some(2), Some(24), Some(0.60), Some(true)).unwrap();
        assert_eq!(photo.focus_id, "photo:1");
        assert!(photo.nodes.iter().any(|n| n.id == "photo:2"));
        assert!(photo.nodes.iter().all(|n| n.asset_id != Some(6)));
        let p_valid: HashSet<&str> = photo.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(photo
            .edges
            .iter()
            .all(|e| p_valid.contains(e.source.as_str()) && p_valid.contains(e.target.as_str())));

        let seed = pick_random_seed(&state, None).unwrap();
        assert!(matches!(seed, Some(1..=5)));
        let _ = fs::remove_dir_all(temp);
    }
}
