import type {
  ContentTag,
  GraphEdgeDto,
  GraphNodeDto,
  MediaAssetDto,
  SemanticGraphDto
} from "@/types/media";
import { contentTagLabels } from "@/types/media";

function filterActiveImages(assets: MediaAssetDto[], onlyUnreviewed: boolean): MediaAssetDto[] {
  return assets.filter(
    (a) => a.mediaType === "image" && (!onlyUnreviewed || !a.reviewed)
  );
}

function conceptLabel(tag: string): string {
  return contentTagLabels[tag as ContentTag] ?? tag;
}

function buildEdgeKey(a: string, b: string, kind: string): string {
  return a < b ? `${a}|${b}|${kind}` : `${b}|${a}|${kind}`;
}

export function buildDemoOverviewGraph(
  assets: MediaAssetDto[],
  samplePerConcept = 2,
  maxPhotos = 48,
  onlyUnreviewed = false
): SemanticGraphDto {
  const images = filterActiveImages(assets, onlyUnreviewed);
  const buckets = new Map<string, { count: number; totalBytes: number; items: MediaAssetDto[] }>();
  const coCounts = new Map<string, number>();

  for (const item of images) {
    const tags = (item.contentTags ?? []).filter((t) => t in contentTagLabels);
    for (const tag of tags) {
      const entry = buckets.get(tag) ?? { count: 0, totalBytes: 0, items: [] };
      entry.count += 1;
      entry.totalBytes += item.fileSize;
      entry.items.push(item);
      buckets.set(tag, entry);
    }
    for (let i = 0; i < tags.length; i += 1) {
      for (let j = i + 1; j < tags.length; j += 1) {
        const key = buildEdgeKey(tags[i], tags[j], "co");
        coCounts.set(key, (coCounts.get(key) ?? 0) + 1);
      }
    }
  }

  const conceptKeys = [...buckets.entries()]
    .sort((a, b) => b[1].count - a[1].count)
    .map(([k]) => k);

  const nodes: GraphNodeDto[] = [];
  const edges: GraphEdgeDto[] = [];
  const edgeSet = new Set<string>();

  for (const key of conceptKeys) {
    const b = buckets.get(key)!;
    nodes.push({
      id: `concept:${key}`,
      kind: "concept",
      label: conceptLabel(key),
      tagKey: key,
      assetId: null,
      count: b.count,
      totalBytes: b.totalBytes,
      hop: 0,
      coverThumbUrl: b.items[0]?.thumbUrl ?? null,
      asset: null
    });
  }

  // 概念关系连边（融合共现与主题亲和度）
  const affinityPairs: Array<[string, string, number]> = [
    ["cat", "dog", 0.72],
    ["cat", "phone", 0.65],
    ["scenery", "camera", 0.78],
    ["food", "drink", 0.75],
    ["shopping", "payment", 0.81],
    ["document", "shopping", 0.64],
    ["document", "payment", 0.66]
  ];

  for (const [a, b, weight] of affinityPairs) {
    if (!buckets.has(a) || !buckets.has(b)) continue;
    const src = `concept:${a}`;
    const dst = `concept:${b}`;
    const key = buildEdgeKey(src, dst, "concept_concept");
    if (!edgeSet.has(key)) {
      edgeSet.add(key);
      edges.push({
        source: src,
        target: dst,
        kind: "concept_concept",
        weight,
        coCount: coCounts.get(buildEdgeKey(a, b, "co")) ?? 1
      });
    }
  }

  for (const [pairKey, co] of coCounts.entries()) {
    const [a, b] = pairKey.split("|");
    if (!a || !b || !buckets.has(a) || !buckets.has(b)) continue;
    const src = `concept:${a}`;
    const dst = `concept:${b}`;
    const key = buildEdgeKey(src, dst, "concept_concept");
    if (!edgeSet.has(key)) {
      edgeSet.add(key);
      edges.push({
        source: src,
        target: dst,
        kind: "concept_concept",
        weight: Math.min(0.92, 0.45 + co * 0.12),
        coCount: co
      });
    }
  }

  const sampled = new Map<number, MediaAssetDto>();
  if (maxPhotos > 0) {
    for (let round = 0; round < samplePerConcept; round += 1) {
      for (const key of conceptKeys) {
        if (sampled.size >= maxPhotos) break;
        const item = buckets.get(key)?.items[round];
        if (item && !sampled.has(item.id)) {
          sampled.set(item.id, item);
        }
      }
    }
  }

  const sampledList = [...sampled.values()];
  for (const item of sampledList) {
    const pid = `photo:${item.id}`;
    nodes.push({
      id: pid,
      kind: "photo",
      label: item.filename,
      tagKey: null,
      assetId: item.id,
      count: 1,
      totalBytes: item.fileSize,
      hop: 1,
      coverThumbUrl: item.thumbUrl,
      asset: item
    });
    for (const tag of item.contentTags ?? []) {
      if (!buckets.has(tag)) continue;
      const cid = `concept:${tag}`;
      const key = `${cid}->${pid}`;
      if (!edgeSet.has(key)) {
        edgeSet.add(key);
        edges.push({
          source: cid,
          target: pid,
          kind: "concept_photo",
          weight: 0.74,
          coCount: 1
        });
      }
    }
  }

  for (let i = 0; i < sampledList.length; i += 1) {
    for (let j = i + 1; j < sampledList.length; j += 1) {
      const a = sampledList[i];
      const b = sampledList[j];
      const sameScene = a.demoScene && a.demoScene === b.demoScene;
      const shared = (a.contentTags ?? []).filter((t) =>
        (b.contentTags ?? []).includes(t)
      );
      if (sameScene || shared.length >= 2) {
        const src = `photo:${a.id}`;
        const dst = `photo:${b.id}`;
        const key = buildEdgeKey(src, dst, "photo_photo");
        if (!edgeSet.has(key)) {
          edgeSet.add(key);
          edges.push({
            source: src,
            target: dst,
            kind: "photo_photo",
            weight: sameScene ? 0.89 : 0.81,
            coCount: 0
          });
        }
      }
    }
  }

  return {
    mode: "overview",
    focusId: "overview",
    focusLabel: "全景星图",
    vectorizedCount: images.length,
    totalImages: images.length,
    activeConcepts: conceptKeys.length,
    nodes,
    edges
  };
}

export function buildDemoTopicGraph(
  assets: MediaAssetDto[],
  tag: string,
  limit = 60,
  minSimilarity = 0.76,
  onlyUnreviewed = false
): SemanticGraphDto {
  const images = filterActiveImages(assets, onlyUnreviewed);
  const matching = images
    .filter((a) => (a.contentTags ?? []).includes(tag as ContentTag))
    .slice(0, limit);
  const centerId = `concept:${tag}`;
  const totalBytes = matching.reduce((acc, a) => acc + a.fileSize, 0);

  const nodes: GraphNodeDto[] = [
    {
      id: centerId,
      kind: "concept",
      label: conceptLabel(tag),
      tagKey: tag,
      assetId: null,
      count: matching.length,
      totalBytes,
      hop: 0,
      coverThumbUrl: matching[0]?.thumbUrl ?? null,
      asset: null
    }
  ];
  const edges: GraphEdgeDto[] = [];
  const edgeSet = new Set<string>();
  const relatedCounts = new Map<string, { count: number; bytes: number }>();

  for (const item of matching) {
    for (const other of item.contentTags ?? []) {
      if (other !== tag && other in contentTagLabels) {
        const prev = relatedCounts.get(other) ?? { count: 0, bytes: 0 };
        prev.count += 1;
        prev.bytes += item.fileSize;
        relatedCounts.set(other, prev);
      }
    }
  }

  const relatedList = [...relatedCounts.entries()]
    .sort((a, b) => b[1].count - a[1].count)
    .slice(0, 6);
  const relatedSet = new Set(relatedList.map(([k]) => k));

  for (const [relKey, stat] of relatedList) {
    const relId = `concept:${relKey}`;
    nodes.push({
      id: relId,
      kind: "concept",
      label: conceptLabel(relKey),
      tagKey: relKey,
      assetId: null,
      count: stat.count,
      totalBytes: stat.bytes,
      hop: 2,
      coverThumbUrl: null,
      asset: null
    });
    edges.push({
      source: centerId,
      target: relId,
      kind: "concept_concept",
      weight: 0.68,
      coCount: stat.count
    });
  }

  for (const item of matching) {
    const pid = `photo:${item.id}`;
    nodes.push({
      id: pid,
      kind: "photo",
      label: item.filename,
      tagKey: null,
      assetId: item.id,
      count: 1,
      totalBytes: item.fileSize,
      hop: 1,
      coverThumbUrl: item.thumbUrl,
      asset: item
    });
    edges.push({
      source: centerId,
      target: pid,
      kind: "concept_photo",
      weight: 0.82,
      coCount: 1
    });
    for (const other of item.contentTags ?? []) {
      if (other !== tag && relatedSet.has(other)) {
        edges.push({
          source: `concept:${other}`,
          target: pid,
          kind: "concept_photo",
          weight: 0.66,
          coCount: 1
        });
      }
    }
  }

  for (let i = 0; i < matching.length; i += 1) {
    for (let j = i + 1; j < matching.length; j += 1) {
      const a = matching[i];
      const b = matching[j];
      const sim = a.demoScene === b.demoScene ? 0.88 : 0.77;
      if (sim >= minSimilarity) {
        const key = buildEdgeKey(`photo:${a.id}`, `photo:${b.id}`, "photo_photo");
        if (!edgeSet.has(key)) {
          edgeSet.add(key);
          edges.push({
            source: `photo:${a.id}`,
            target: `photo:${b.id}`,
            kind: "photo_photo",
            weight: sim,
            coCount: 0
          });
        }
      }
    }
  }

  return {
    mode: "topic",
    focusId: centerId,
    focusLabel: conceptLabel(tag),
    vectorizedCount: images.length,
    totalImages: images.length,
    activeConcepts: relatedSet.size + 1,
    nodes,
    edges
  };
}

export function buildDemoPhotoGraph(
  assets: MediaAssetDto[],
  assetId: number,
  depth = 2,
  limit = 56,
  minSimilarity = 0.72,
  includeConcepts = true
): SemanticGraphDto {
  const images = filterActiveImages(assets, false);
  const center = images.find((a) => a.id === assetId) ?? images[0];
  if (!center) {
    return {
      mode: "photo",
      focusId: `photo:${assetId}`,
      focusLabel: "未找到照片",
      vectorizedCount: 0,
      totalImages: 0,
      activeConcepts: 0,
      nodes: [],
      edges: []
    };
  }

  const scored = images
    .filter((a) => a.id !== center.id)
    .map((a) => {
      const sameScene = a.demoScene && a.demoScene === center.demoScene ? 0.24 : 0;
      const shared = (a.contentTags ?? []).filter((t) =>
        (center.contentTags ?? []).includes(t)
      ).length;
      const sim = Math.min(0.95, 0.64 + sameScene + shared * 0.11);
      return { asset: a, sim };
    })
    .filter((x) => x.sim >= minSimilarity)
    .sort((a, b) => b.sim - a.sim)
    .slice(0, Math.max(8, limit - 1));

  const nodes: GraphNodeDto[] = [
    {
      id: `photo:${center.id}`,
      kind: "photo",
      label: center.filename,
      tagKey: null,
      assetId: center.id,
      count: 1,
      totalBytes: center.fileSize,
      hop: 0,
      coverThumbUrl: center.thumbUrl,
      asset: center
    }
  ];
  const edges: GraphEdgeDto[] = [];
  const hop1Cutoff = Math.max(3, Math.ceil(scored.length * 0.55));
  const selectedAssets: MediaAssetDto[] = [center];

  scored.forEach(({ asset, sim }, idx) => {
    const hop = idx < hop1Cutoff || depth <= 1 ? 1 : 2;
    selectedAssets.push(asset);
    nodes.push({
      id: `photo:${asset.id}`,
      kind: "photo",
      label: asset.filename,
      tagKey: null,
      assetId: asset.id,
      count: 1,
      totalBytes: asset.fileSize,
      hop,
      coverThumbUrl: asset.thumbUrl,
      asset
    });
    const anchor = hop === 1 ? center : scored[idx % hop1Cutoff]?.asset ?? center;
    edges.push({
      source: `photo:${anchor.id}`,
      target: `photo:${asset.id}`,
      kind: "photo_photo",
      weight: sim,
      coCount: 0
    });
  });

  if (includeConcepts) {
    const tagStats = new Map<string, { count: number; bytes: number }>();
    for (const item of selectedAssets) {
      for (const tag of item.contentTags ?? []) {
        if (tag in contentTagLabels) {
          const prev = tagStats.get(tag) ?? { count: 0, bytes: 0 };
          prev.count += 1;
          prev.bytes += item.fileSize;
          tagStats.set(tag, prev);
        }
      }
    }
    const topTags = [...tagStats.entries()]
      .sort((a, b) => b[1].count - a[1].count)
      .slice(0, 5);
    const tagSet = new Set(topTags.map(([k]) => k));
    for (const [tag, stat] of topTags) {
      nodes.push({
        id: `concept:${tag}`,
        kind: "concept",
        label: conceptLabel(tag),
        tagKey: tag,
        assetId: null,
        count: stat.count,
        totalBytes: stat.bytes,
        hop: 1,
        coverThumbUrl: null,
        asset: null
      });
    }
    for (const item of selectedAssets) {
      for (const tag of item.contentTags ?? []) {
        if (tagSet.has(tag)) {
          edges.push({
            source: `concept:${tag}`,
            target: `photo:${item.id}`,
            kind: "concept_photo",
            weight: item.id === center.id ? 0.85 : 0.65,
            coCount: 1
          });
        }
      }
    }
  }

  return {
    mode: "photo",
    focusId: `photo:${center.id}`,
    focusLabel: center.filename,
    vectorizedCount: images.length,
    totalImages: images.length,
    activeConcepts: Object.keys(contentTagLabels).length,
    nodes,
    edges
  };
}
