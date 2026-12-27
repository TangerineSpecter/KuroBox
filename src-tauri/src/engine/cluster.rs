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

/// 余弦相似度计算（保留供外部与测试复用）。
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

/// 并查集（Union-Find），迭代路径减半 + 按秩合并，避免超长链式合并引发栈溢出。
pub struct DisjointSet {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl DisjointSet {
    pub fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
            rank: vec![0; n],
        }
    }

    pub fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let p = self.parent[x];
            self.parent[x] = self.parent[p];
            x = self.parent[x];
        }
        x
    }

    pub fn union(&mut self, a: usize, b: usize) {
        let mut ra = self.find(a);
        let mut rb = self.find(b);
        if ra == rb {
            return;
        }
        if self.rank[ra] < self.rank[rb] {
            std::mem::swap(&mut ra, &mut rb);
        }
        self.parent[rb] = ra;
        if self.rank[ra] == self.rank[rb] {
            self.rank[ra] = self.rank[ra].saturating_add(1);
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

/// 精确鸽巢多索引 LSH 分桶 + 时间窗口预聚类，保证任意汉明距离 <= threshold 零漏召且杜绝 O(N^2) 退化。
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

    // 1. 先按 (is_screenshot, phash) 精确聚合并提取唯一代表，既加速连拍也防止低熵纯色桶爆炸
    let mut exact_reps: HashMap<(bool, u64), usize> = HashMap::with_capacity(n);
    let mut reps: Vec<usize> = Vec::with_capacity(n);
    for (idx, item) in sorted.iter().enumerate() {
        let key = (item.is_screenshot, item.phash as u64);
        if let Some(&rep) = exact_reps.get(&key) {
            dsu.union(rep, idx);
        } else {
            exact_reps.insert(key, idx);
            reps.push(idx);
        }
    }

    // 2. 精确鸽巢分段（k = threshold + 1 段）：汉明距离 <= threshold 时至少有一段完全一致
    //    Strict(3)->4 段, Standard(5)->6 段, Loose(8)->9 段（覆盖全 64 bit）
    let bands = (threshold as usize) + 1;
    let mut ranges: Vec<(u32, u64)> = Vec::with_capacity(bands);
    let mut bit_pos = 0u32;
    let base_bits = 64 / (bands as u32);
    let extra = 64 % (bands as u32);
    for b in 0..bands {
        let width = base_bits + u32::from((b as u32) < extra);
        let mask = if width >= 64 {
            u64::MAX
        } else {
            (1u64 << width) - 1
        };
        ranges.push((bit_pos, mask));
        bit_pos += width;
    }

    // 仅对唯一代表构建分桶并按 (is_screenshot, segment) 分组，避免跨截图比较
    let mut band_buckets: Vec<HashMap<(bool, u16), Vec<usize>>> =
        (0..bands).map(|_| HashMap::new()).collect();
    for &idx in &reps {
        let item = &sorted[idx];
        let h = item.phash as u64;
        for (b, &(shift, mask)) in ranges.iter().enumerate() {
            let seg = ((h >> shift) & mask) as u16;
            band_buckets[b]
                .entry((item.is_screenshot, seg))
                .or_default()
                .push(idx);
        }
    }

    for bucket_map in &band_buckets {
        for indices in bucket_map.values() {
            let m = indices.len();
            if m < 2 {
                continue;
            }
            for a in 0..m {
                let i = indices[a];
                let hi = sorted[i].phash;
                for b in (a + 1)..m {
                    let j = indices[b];
                    if hamming_distance(hi, sorted[j].phash) <= threshold {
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
        // 云端高置信完全重复：所有成员均为云端且体积/分辨率一致，且对任意两成员哈希距离 <= 2
        let first = &sorted[indices[0]];
        let all_cloud_meta = indices.iter().all(|&idx| {
            let c = &sorted[idx];
            c.is_cloud_only
                && c.file_size == first.file_size
                && c.width == first.width
                && c.height == first.height
        });
        let all_cloud_dup = all_cloud_meta
            && if indices.len() <= 32 {
                indices.iter().enumerate().all(|(a, &i)| {
                    indices[a + 1..]
                        .iter()
                        .all(|&j| hamming_distance(sorted[i].phash, sorted[j].phash) <= 2)
                })
            } else {
                indices
                    .iter()
                    .all(|&idx| hamming_distance(sorted[idx].phash, first.phash) <= 1)
            };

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

/// 基于 USearch HNSW 的向量近似相似聚类（异常时自动回退内存余弦检索），返回 len >= 2 的连通分组。
pub fn cluster_by_feature_vectors(
    candidates: &[(i64, Vec<f32>)],
    level: SimilarityLevel,
) -> Vec<Vec<i64>> {
    use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

    let Some(dim) = candidates
        .iter()
        .find(|(_, vec)| !vec.is_empty())
        .map(|(_, vec)| vec.len())
    else {
        return Vec::new();
    };

    let valid: Vec<(i64, &[f32])> = candidates
        .iter()
        .filter(|(_, vec)| {
            vec.len() == dim && vec.iter().map(|v| v * v).sum::<f32>() > f32::EPSILON
        })
        .map(|(id, vec)| (*id, vec.as_slice()))
        .collect();

    if valid.len() < 2 {
        return Vec::new();
    }

    let min_cosine = match level {
        SimilarityLevel::Strict => 0.94,
        SimilarityLevel::Standard => 0.89,
        SimilarityLevel::Loose => 0.84,
    };
    let max_distance = (1.0 - min_cosine) + 1e-5;

    let mut dsu = DisjointSet::new(valid.len());
    let hnsw_ok = (|| -> Result<(), String> {
        let index = Index::new(&IndexOptions {
            dimensions: dim,
            metric: MetricKind::Cos,
            quantization: ScalarKind::F32,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
        index.reserve(valid.len()).map_err(|e| e.to_string())?;

        for (i, (_, vec)) in valid.iter().enumerate() {
            index.add(i as u64, vec).map_err(|e| e.to_string())?;
        }

        let k = 9.min(valid.len());
        for (i, (_, vec)) in valid.iter().enumerate() {
            let matches = index.search(vec, k).map_err(|e| e.to_string())?;
            for (key, dist) in matches.keys.into_iter().zip(matches.distances) {
                let j = key as usize;
                if j != i && j < valid.len() && dist <= max_distance {
                    dsu.union(i, j);
                }
            }
        }
        Ok(())
    })();

    if hnsw_ok.is_err() {
        let id_to_idx: HashMap<i64, usize> = valid
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, i))
            .collect();
        for (i, (_, vec_a)) in valid.iter().enumerate() {
            let mut hits: Vec<(i64, f32)> = valid
                .iter()
                .filter_map(|(id_b, vec_b)| {
                    let sim = cosine_similarity(vec_a, vec_b);
                    (sim >= min_cosine).then_some((*id_b, sim))
                })
                .collect();
            hits.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (hit_id, _) in hits.into_iter().take(8) {
                if let Some(&j) = id_to_idx.get(&hit_id) {
                    if j != i {
                        dsu.union(i, j);
                    }
                }
            }
        }
    }

    let mut clusters: HashMap<usize, Vec<i64>> = HashMap::new();
    for (i, (id, _)) in valid.iter().enumerate() {
        clusters.entry(dsu.find(i)).or_default().push(*id);
    }
    clusters
        .into_values()
        .filter(|member_ids| member_ids.len() >= 2)
        .collect()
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

    #[test]
    fn clusters_similar_feature_vectors_via_hnsw() {
        let candidates = vec![
            (1, vec![1.0, 0.0, 0.0, 0.0]),
            (2, vec![0.99, 0.14, 0.0, 0.0]), // 与 1 高度相似（cos > 0.98）
            (3, vec![0.0, 1.0, 0.0, 0.0]),   // 正交
            (4, vec![0.0, 0.0, 0.0, 0.0]),   // 零向量，应忽略
            (5, vec![1.0, 0.0]),             // 异维向量，应忽略
        ];
        let mut groups = cluster_by_feature_vectors(&candidates, SimilarityLevel::Standard);
        assert_eq!(groups.len(), 1);
        groups[0].sort();
        assert_eq!(groups[0], vec![1, 2]);
    }
}

