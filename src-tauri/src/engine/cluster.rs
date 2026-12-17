use crate::engine::dedup::hamming_distance;
use std::collections::HashMap;

/// 相似度档位（对齐架构方案 5.1 节三档动态阈值）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimilarityLevel {
    Strict,
    Standard,
    Loose,
}

impl SimilarityLevel {
    pub fn from_str_key(s: &str) -> Self {
        match s {
            "strict" => Self::Strict,
            "loose" => Self::Loose,
            _ => Self::Standard,
        }
    }

    pub fn dhash_threshold(self) -> u32 {
        match self {
            Self::Strict => 3,
            Self::Standard => 5,
            Self::Loose => 8,
        }
    }
}

/// 向量检索抽象接口（Phase 1 提供内存余弦检索；Phase 2 无缝替换为 USearch HNSW 索引）
pub trait VectorIndex: Send + Sync {
    fn insert(&mut self, asset_id: i64, embedding: Vec<f32>);
    fn search_similar(&self, query: &[f32], top_k: usize, min_cosine: f32) -> Vec<(i64, f32)>;
}

#[derive(Default)]
pub struct InMemoryCosineIndex {
    entries: Vec<(i64, Vec<f32>)>,
}

impl VectorIndex for InMemoryCosineIndex {
    fn insert(&mut self, asset_id: i64, embedding: Vec<f32>) {
        if !embedding.is_empty() {
            self.entries.push((asset_id, embedding));
        }
    }

    fn search_similar(&self, query: &[f32], top_k: usize, min_cosine: f32) -> Vec<(i64, f32)> {
        let mut hits: Vec<(i64, f32)> = self
            .entries
            .iter()
            .filter_map(|(id, vec)| {
                let sim = cosine_similarity(query, vec);
                if sim >= min_cosine {
                    Some((*id, sim))
                } else {
                    None
                }
            })
            .collect();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
        hits.truncate(top_k);
        hits
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= f32::EPSILON {
        0.0
    } else {
        dot / denom
    }
}

/// 并查集（Union-Find），用于将相似关系合并为连通组。
pub struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    pub fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    pub fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            let root = self.find(self.parent[x]);
            self.parent[x] = root;
        }
        self.parent[x]
    }

    pub fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

#[derive(Debug, Clone)]
pub struct HashCandidate {
    pub asset_id: i64,
    pub phash: i64,
    pub taken_at: i64,
    pub file_size: i64,
    pub width: i32,
    pub height: i32,
    pub is_cloud_only: bool,
    pub is_screenshot: bool,
}

/// 时间窗口预聚类（5 分钟连拍窗口）+ dHash 汉明距离聚类，返回 (group_type, member_asset_ids)。
pub fn cluster_by_phash(
    candidates: &[HashCandidate],
    level: SimilarityLevel,
) -> Vec<(String, Vec<i64>)> {
    if candidates.len() < 2 {
        return Vec::new();
    }

    let mut sorted = candidates.to_vec();
    sorted.sort_by_key(|c| c.taken_at);

    let threshold = level.dhash_threshold();
    let n = sorted.len();
    let mut dsu = DisjointSet::new(n);

    // 1. 时间窗口连拍预聚类（5 分钟内优先比较，O(n * k) 极速覆盖高频连拍）
    const BURST_WINDOW_SECS: i64 = 300;
    for i in 0..n {
        for j in (i + 1)..n {
            if sorted[j].taken_at - sorted[i].taken_at > BURST_WINDOW_SECS {
                break;
            }
            if sorted[i].is_screenshot != sorted[j].is_screenshot {
                continue;
            }
            if hamming_distance(sorted[i].phash, sorted[j].phash) <= threshold {
                dsu.union(i, j);
            }
        }
    }

    // 2. 跨时间多索引哈希分桶（将 64-bit 分为 4 段 16-bit，汉明距离 <= 3 必至少有一段完全命中）
    let mut buckets: [HashMap<u16, Vec<usize>>; 4] = Default::default();
    for (idx, item) in sorted.iter().enumerate() {
        let h = item.phash as u64;
        for band in 0..4 {
            let key = ((h >> (band * 16)) & 0xFFFF) as u16;
            buckets[band].entry(key).or_default().push(idx);
        }
    }

    for band in 0..4 {
        for indices in buckets[band].values() {
            if indices.len() < 2 || indices.len() > 256 {
                continue;
            }
            for a in 0..indices.len() {
                for b in (a + 1)..indices.len() {
                    let i = indices[a];
                    let j = indices[b];
                    if sorted[i].is_screenshot != sorted[j].is_screenshot {
                        continue;
                    }
                    if hamming_distance(sorted[i].phash, sorted[j].phash) <= threshold {
                        dsu.union(i, j);
                    }
                }
            }
        }
    }

    let mut groups_map: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let root = dsu.find(i);
        groups_map.entry(root).or_default().push(i);
    }

    let mut output = Vec::new();
    for indices in groups_map.into_values() {
        if indices.len() < 2 {
            continue;
        }
        // 判断是否为云端高置信完全重复：汉明距离 <= 2 且分辨率/体积一致
        let first = &sorted[indices[0]];
        let all_cloud_dup = indices.iter().all(|&idx| {
            let c = &sorted[idx];
            c.is_cloud_only
                && c.file_size == first.file_size
                && c.width == first.width
                && c.height == first.height
                && hamming_distance(c.phash, first.phash) <= 2
        });

        let time_span = sorted[*indices.last().unwrap()].taken_at - sorted[indices[0]].taken_at;
        let group_type = if all_cloud_dup {
            "cloud_dup"
        } else if time_span <= 30 {
            "burst"
        } else {
            "similar"
        };

        let ids: Vec<i64> = indices.into_iter().map(|i| sorted[i].asset_id).collect();
        output.push((group_type.to_string(), ids));
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_burst_photos_within_time_window() {
        let items = vec![
            HashCandidate {
                asset_id: 10,
                phash: 0b1010_1010_1111_0000,
                taken_at: 1_700_000_000,
                file_size: 3_000_000,
                width: 4032,
                height: 3024,
                is_cloud_only: false,
                is_screenshot: false,
            },
            HashCandidate {
                asset_id: 11,
                phash: 0b1010_1010_1111_0011, // hamming distance = 2
                taken_at: 1_700_000_003,
                file_size: 2_980_000,
                width: 4032,
                height: 3024,
                is_cloud_only: false,
                is_screenshot: false,
            },
            HashCandidate {
                asset_id: 12,
                phash: !0b1010_1010_1111_0000,
                taken_at: 1_700_050_000,
                file_size: 4_100_000,
                width: 4032,
                height: 3024,
                is_cloud_only: false,
                is_screenshot: false,
            },
            HashCandidate {
                asset_id: 13,
                phash: 0b1010_1010_1111_0000, // 同 pHash 但为系统截图，禁止混入实拍组
                taken_at: 1_700_000_001,
                file_size: 1_200_000,
                width: 1170,
                height: 2532,
                is_cloud_only: false,
                is_screenshot: true,
            },
        ];

        let clusters = cluster_by_phash(&items, SimilarityLevel::Standard);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].0, "burst");
        assert_eq!(clusters[0].1, vec![10, 11]);
    }
}

