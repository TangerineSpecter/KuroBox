<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  fetchSemanticGraphOverview,
  fetchSemanticGraphPhoto,
  fetchSemanticGraphTopic,
  fetchSemanticRandomSeed
} from "@/api/commands";
import AssetPreview from "@/components/gallery/AssetPreview.vue";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
import {
  contentTagLabels,
  type ContentTag,
  type GraphNodeDto,
  type MediaAssetDto,
  type SemanticGraphDto
} from "@/types/media";
import { CONCEPT_FAMILIES, ForceGraphEngine, getConceptFamily } from "@/utils/forceGraph";
import { formatBytes, formatDateTime, formatResolution } from "@/utils/format";

interface GraphTrailEntry {
  mode: "overview" | "topic" | "photo";
  key: string;
  label: string;
}

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();

const canvasWrap = ref<HTMLDivElement | null>(null);
const canvasEl = ref<HTMLCanvasElement | null>(null);
let engine: ForceGraphEngine | null = null;
let resizeObserver: ResizeObserver | null = null;

const graph = ref<SemanticGraphDto | null>(null);
const loading = ref(false);
const loadError = ref("");
const trail = ref<GraphTrailEntry[]>([{ mode: "overview", key: "overview", label: "全景星图" }]);
const selectedNode = ref<GraphNodeDto | null>(null);
const hoveredNode = ref<GraphNodeDto | null>(null);
const searchQuery = ref("");
const zoomPercent = ref(100);
const inspectorOpen = ref(false);
const settingsPopoverOpen = ref(false);

// 图谱调参控件
const minSimilarity = ref(0.74);
const nodeLimit = ref(60);
const showOverviewPhotos = ref(true);
const showConceptsInPhoto = ref(true);
const onlyUnreviewed = ref(false);

let activeRequest = 0;

const currentTrail = computed(() => trail.value[trail.value.length - 1]);
const demoPool = computed<MediaAssetDto[]>(() => library.galleryAssets);
const isFocusedConcept = computed(
  () =>
    graph.value?.mode === "topic" &&
    selectedNode.value?.kind === "concept" &&
    selectedNode.value.id === graph.value.focusId
);
const isFocusedPhoto = computed(
  () =>
    graph.value?.mode === "photo" &&
    selectedNode.value?.kind === "photo" &&
    selectedNode.value.id === graph.value.focusId
);

const isEmptyUnvectorized = computed(() => {
  if (library.isDemoMode) return false;
  if (!graph.value) return false;
  return graph.value.vectorizedCount === 0;
});

const conceptNodes = computed(() =>
  (graph.value?.nodes ?? [])
    .filter((n) => n.kind === "concept")
    .sort((a, b) => b.count - a.count)
);

const searchMatches = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  if (!q || !graph.value) return [];
  return graph.value.nodes
    .filter((n) => {
      const hay = `${n.label} ${n.tagKey ?? ""} ${n.asset?.filename ?? ""}`.toLowerCase();
      return hay.includes(q);
    })
    .slice(0, 8);
});

const selectedNeighbors = computed(() => {
  const target = selectedNode.value;
  const g = graph.value;
  if (!target || !g) return [];
  const nodeMap = new Map(g.nodes.map((n) => [n.id, n]));
  const items: Array<{ node: GraphNodeDto; weight: number; kind: string }> = [];
  for (const edge of g.edges) {
    if (edge.source === target.id) {
      const peer = nodeMap.get(edge.target);
      if (peer) items.push({ node: peer, weight: edge.weight, kind: edge.kind });
    } else if (edge.target === target.id) {
      const peer = nodeMap.get(edge.source);
      if (peer) items.push({ node: peer, weight: edge.weight, kind: edge.kind });
    }
  }
  return items.sort((a, b) => b.weight - a.weight);
});

const selectedConceptSamples = computed(() =>
  selectedNeighbors.value
    .filter((x) => x.node.kind === "photo" && x.node.asset)
    .map((x) => x.node.asset!)
    .slice(0, 9)
);

const selectedRelatedConcepts = computed(() =>
  selectedNeighbors.value
    .filter((x) => x.node.kind === "concept")
    .slice(0, 8)
);

const selectedPhotoNeighbors = computed(() =>
  selectedNeighbors.value
    .filter((x) => x.node.kind === "photo" && x.node.asset)
    .slice(0, 8)
);

function syncEngine(preserveSelection = false) {
  if (!engine || !graph.value) return;
  hoveredNode.value = null;
  engine.setData(
    graph.value.mode,
    graph.value.focusId,
    graph.value.nodes,
    graph.value.edges,
    preserveSelection
  );
  if (!preserveSelection) {
    const focus = graph.value.nodes.find((n) => n.id === graph.value?.focusId) ?? null;
    selectedNode.value = graph.value.mode === "overview" ? null : focus;
    if (selectedNode.value) {
      engine.setSelectedId(selectedNode.value.id);
    }
  }
}

async function loadTrailEntry(entry: GraphTrailEntry, pushTrail = false) {
  const reqId = ++activeRequest;
  loading.value = true;
  loadError.value = "";
  try {
    let data: SemanticGraphDto;
    if (entry.mode === "overview") {
      data = await fetchSemanticGraphOverview({
        samplePerConcept: 2,
        maxPhotos: showOverviewPhotos.value ? nodeLimit.value : 0,
        onlyUnreviewed: onlyUnreviewed.value,
        demoAssets: demoPool.value
      });
    } else if (entry.mode === "topic") {
      data = await fetchSemanticGraphTopic(entry.key, {
        limit: nodeLimit.value,
        minSimilarity: minSimilarity.value,
        onlyUnreviewed: onlyUnreviewed.value,
        demoAssets: demoPool.value
      });
    } else {
      data = await fetchSemanticGraphPhoto(Number(entry.key), {
        depth: 2,
        limit: nodeLimit.value,
        minSimilarity: minSimilarity.value,
        includeConcepts: showConceptsInPhoto.value,
        demoAssets: demoPool.value
      });
    }
    if (reqId !== activeRequest) return;
    graph.value = data;
    if (pushTrail) {
      const idx = trail.value.findIndex((t) => t.mode === entry.mode && t.key === entry.key);
      if (idx >= 0) {
        trail.value = trail.value.slice(0, idx + 1);
      } else {
        trail.value.push({ ...entry, label: data.focusLabel || entry.label });
      }
    } else if (trail.value.length > 0) {
      trail.value[trail.value.length - 1].label = data.focusLabel || entry.label;
    }
    syncEngine(false);
  } catch (err) {
    if (reqId === activeRequest) {
      loadError.value = String(err);
    }
  } finally {
    if (reqId === activeRequest) {
      loading.value = false;
    }
  }
}

function goHome() {
  trail.value = [{ mode: "overview", key: "overview", label: "全景星图" }];
  void loadTrailEntry(trail.value[0], false);
}

function jumpTrail(index: number) {
  const target = trail.value[index];
  if (!target) return;
  trail.value = trail.value.slice(0, index + 1);
  void loadTrailEntry(target, false);
}

function exploreTopic(tagKey: string, label?: string) {
  const text = label || contentTagLabels[tagKey as ContentTag] || tagKey;
  void loadTrailEntry({ mode: "topic", key: tagKey, label: text }, true);
}

function explorePhoto(assetId: number, filename?: string) {
  void loadTrailEntry(
    { mode: "photo", key: String(assetId), label: filename || `照片 #${assetId}` },
    true
  );
}

function exploreNode(node: GraphNodeDto) {
  if (node.kind === "concept" && node.tagKey) {
    exploreTopic(node.tagKey, node.label);
  } else if (node.kind === "photo" && node.assetId != null) {
    explorePhoto(node.assetId, node.label);
  }
}

async function handleRandomRoam() {
  try {
    const seedId = await fetchSemanticRandomSeed({
      onlyUnreviewed: onlyUnreviewed.value,
      demoAssets: demoPool.value
    });
    if (seedId == null) {
      library.showToast("当前还没有可用于漫游的照片");
      return;
    }
    explorePhoto(seedId);
  } catch (err) {
    library.showToast(String(err));
  }
}

function openAssetLightbox(asset: MediaAssetDto, extraList: MediaAssetDto[] = []) {
  const seen = new Set<number>([asset.id]);
  const list = [asset];
  for (const item of extraList) {
    if (!seen.has(item.id)) {
      seen.add(item.id);
      list.push(item);
    }
  }
  lightbox.open({
    title: "照片星图 · 预览",
    entries: list.map((item, idx) => ({
      asset: item,
      badgeText: idx === 0 ? "当前照片" : "相似照片"
    })),
    startIndex: 0
  });
}

function openTopicCleanup(tagKey: string, label: string) {
  void cleanup.openCategoryModal("all", {
    contentTags: [tagKey as ContentTag],
    title: `主题：${label}`,
    subtitle: "来自照片星图的主题筛选"
  });
}

async function handleTrashAsset(asset: MediaAssetDto) {
  const res = await library.cleanAssets([asset], "all");
  if (!res || res.deletedCount === 0) return;
  const failed = new Set(res.failedIds);
  if (!failed.has(asset.id) && graph.value) {
    const removeId = `photo:${asset.id}`;
    graph.value = {
      ...graph.value,
      nodes: graph.value.nodes.filter((n) => n.id !== removeId),
      edges: graph.value.edges.filter((e) => e.source !== removeId && e.target !== removeId)
    };
    engine?.removeAssetNodes([asset.id]);
    if (selectedNode.value?.id === removeId) {
      selectedNode.value = null;
    }
  }
}

function handleSearchEnter() {
  const first = searchMatches.value[0];
  if (first) {
    engine?.focusNode(first.id, 1.15);
    selectedNode.value = first;
    inspectorOpen.value = true;
  }
}

function selectSearchMatch(node: GraphNodeDto) {
  engine?.focusNode(node.id, 1.15);
  selectedNode.value = node;
  inspectorOpen.value = true;
}

watch(searchQuery, (q) => {
  engine?.setSearchQuery(q);
});

watch([minSimilarity, nodeLimit, showOverviewPhotos, showConceptsInPhoto, onlyUnreviewed], () => {
  if (currentTrail.value) {
    void loadTrailEntry(currentTrail.value, false);
  }
});

onMounted(() => {
  if (canvasEl.value) {
    engine = new ForceGraphEngine(canvasEl.value, {
      onHover: (node) => {
        hoveredNode.value = node;
      },
      onSelect: (node) => {
        selectedNode.value = node;
        if (node) inspectorOpen.value = true;
      },
      onExplore: (node) => {
        exploreNode(node);
      },
      onZoomChange: (scale) => {
        zoomPercent.value = Math.round(scale * 100);
      }
    });
  }
  if (canvasWrap.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry && engine) {
        engine.resize(entry.contentRect.width, entry.contentRect.height);
      }
    });
    resizeObserver.observe(canvasWrap.value);
  }
  void loadTrailEntry(trail.value[0], false);
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  engine?.destroy();
  engine = null;
});
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col gap-3.5 overflow-hidden lg:flex-row">
    <!-- 左侧交互式星图画布 -->
    <div
      ref="canvasWrap"
      class="relative flex min-h-[340px] min-w-0 flex-1 overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[#181714] shadow-[0_12px_32px_rgba(24,22,18,0.16)]"
    >
      <canvas ref="canvasEl" class="block h-full w-full touch-none"></canvas>

      <!-- 顶部悬浮导航与搜索栏 -->
      <div class="pointer-events-none absolute inset-x-3.5 top-3.5 z-10 flex flex-wrap items-center justify-between gap-2">
        <!-- 面包屑路径 -->
        <nav
          class="pointer-events-auto flex max-w-full items-center gap-1 rounded-[12px] border border-[rgba(214,184,108,0.24)] bg-[rgba(24,23,20,0.82)] px-2.5 py-1.5 text-[12px] text-[#E6DFCF] backdrop-blur-md"
          aria-label="星图浏览路径"
        >
          <button
            v-for="(item, idx) in trail"
            :key="`${item.mode}-${item.key}-${idx}`"
            type="button"
            class="inline-flex max-w-[160px] cursor-pointer items-center gap-1 truncate rounded-[7px] px-1.5 py-0.5 transition hover:bg-[rgba(247,243,233,0.1)]"
            :class="idx === trail.length - 1 ? 'font-bold text-[#EBD499]' : 'text-[#C8C0AE]'"
            @click="jumpTrail(idx)"
          >
            <span v-if="idx > 0" class="text-[#7D7565]">/</span>
            <span class="truncate">{{ item.label }}</span>
          </button>
        </nav>

        <!-- 搜索与随机漫游 -->
        <div class="pointer-events-auto relative flex items-center gap-2">
          <div class="relative">
            <input
              v-model="searchQuery"
              type="text"
              placeholder="搜主题或文件名…"
              class="w-[184px] rounded-[11px] border border-[rgba(214,184,108,0.24)] bg-[rgba(24,23,20,0.84)] py-1.5 pr-7 pl-8 text-[12px] text-[#FAF6EE] placeholder-[#8C8577] backdrop-blur-md outline-none transition focus:w-[220px] focus:border-[#D6B86C]"
              @keydown.enter.prevent="handleSearchEnter"
            />
            <svg
              class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-[#9D978B]"
              width="13"
              height="13"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.2"
            >
              <circle cx="11" cy="11" r="7" />
              <path d="M20 20l-3.5-3.5" />
            </svg>
            <button
              v-if="searchQuery"
              type="button"
              class="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer text-[11px] text-[#9D978B] hover:text-[#FAF6EE]"
              aria-label="清空搜索"
              @click="searchQuery = ''"
            >
              ✕
            </button>

            <!-- 匹配联想列表 -->
            <div
              v-if="searchMatches.length > 0"
              class="absolute top-[calc(100%+6px)] right-0 z-20 w-[236px] overflow-hidden rounded-[12px] border border-[rgba(214,184,108,0.28)] bg-[rgba(28,27,23,0.95)] p-1 shadow-[0_12px_28px_rgba(0,0,0,0.42)] backdrop-blur-md"
            >
              <button
                v-for="m in searchMatches"
                :key="m.id"
                type="button"
                class="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[12px] text-[#F7F3E9] transition hover:bg-[rgba(214,184,108,0.16)]"
                @click="selectSearchMatch(m)"
              >
                <span class="truncate font-medium">{{ m.label }}</span>
                <span class="shrink-0 text-[10.5px] text-[#9D978B]">
                  {{ m.kind === "concept" ? `${m.count}张` : "照片" }}
                </span>
              </button>
            </div>
          </div>

          <button
            type="button"
            class="inline-flex cursor-pointer items-center gap-1.5 rounded-[11px] border border-[rgba(214,184,108,0.34)] bg-[rgba(34,32,27,0.9)] px-3 py-1.5 text-[12px] font-semibold text-[#EBD499] backdrop-blur-md transition hover:border-[#D6B86C] hover:bg-[rgba(48,44,36,0.95)]"
            title="随机抽一张照片开始漫游"
            @click="handleRandomRoam"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
              <path d="M16 3h5v5" />
              <path d="M4 20L21 3" />
              <path d="M21 16v5h-5" />
              <path d="M15 15l6 6" />
              <path d="M4 4l5 5" />
            </svg>
            <span>随机漫游</span>
          </button>

          <button
            type="button"
            class="inline-flex cursor-pointer items-center gap-1 rounded-[11px] border border-[rgba(250,246,238,0.16)] bg-[rgba(28,27,23,0.84)] px-2.5 py-1.5 text-[12px] font-semibold text-[#E6DFCF] backdrop-blur-md transition hover:bg-[rgba(45,42,36,0.95)]"
            :title="inspectorOpen ? '收起右侧检视面板' : '展开右侧检视面板'"
            @click="inspectorOpen = !inspectorOpen"
          >
            <span>{{ inspectorOpen ? "收起面板" : "详情面板" }}</span>
          </button>
        </div>
      </div>

      <!-- 悬停即时提示条（左下角上方） -->
      <div
        v-if="hoveredNode && hoveredNode.id !== selectedNode?.id"
        class="pointer-events-none absolute bottom-14 left-3.5 z-10 rounded-[10px] border border-[rgba(214,184,108,0.28)] bg-[rgba(24,23,20,0.88)] px-3 py-1.5 text-[11.5px] text-[#F7F3E9] backdrop-blur-md"
      >
        <span class="font-bold text-[#EBD499]">{{ hoveredNode.label }}</span>
        <span class="ml-2 text-[#B8B0A0]">
          {{
            hoveredNode.kind === "concept"
              ? `${hoveredNode.count} 张照片 · 双击进入此主题`
              : `${formatBytes(hoveredNode.totalBytes)} · 双击以此图漫游`
          }}
        </span>
      </div>

      <!-- 左下悬浮控制条 -->
      <div class="pointer-events-auto absolute bottom-3.5 left-3.5 z-10 flex items-center gap-1.5">
        <div class="flex items-center overflow-hidden rounded-[11px] border border-[rgba(214,184,108,0.22)] bg-[rgba(24,23,20,0.86)] text-[12px] text-[#EFE8D8] backdrop-blur-md">
          <button
            type="button"
            class="cursor-pointer px-2.5 py-1.5 transition hover:bg-[rgba(247,243,233,0.1)]"
            title="缩小"
            @click="engine?.zoomBy(0.82)"
          >
            −
          </button>
          <span class="serif-num min-w-[44px] text-center text-[11px] text-[#CFC7B5]">
            {{ zoomPercent }}%
          </span>
          <button
            type="button"
            class="cursor-pointer px-2.5 py-1.5 transition hover:bg-[rgba(247,243,233,0.1)]"
            title="放大"
            @click="engine?.zoomBy(1.22)"
          >
            +
          </button>
        </div>

        <button
          type="button"
          class="cursor-pointer rounded-[11px] border border-[rgba(214,184,108,0.22)] bg-[rgba(24,23,20,0.86)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[#EFE8D8] backdrop-blur-md transition hover:bg-[rgba(247,243,233,0.12)]"
          @click="engine?.fitToView(true)"
        >
          适应画布
        </button>

        <button
          type="button"
          class="cursor-pointer rounded-[11px] border border-[rgba(214,184,108,0.22)] bg-[rgba(24,23,20,0.86)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[#EFE8D8] backdrop-blur-md transition hover:bg-[rgba(247,243,233,0.12)]"
          @click="engine?.reheat()"
        >
          重新排布
        </button>

        <div class="relative">
          <button
            type="button"
            class="cursor-pointer rounded-[11px] border px-2.5 py-1.5 text-[11.5px] font-semibold backdrop-blur-md transition"
            :class="
              settingsPopoverOpen
                ? 'border-[#D6B86C] bg-[rgba(214,184,108,0.18)] text-[#EBD499]'
                : 'border-[rgba(214,184,108,0.22)] bg-[rgba(24,23,20,0.86)] text-[#EFE8D8] hover:bg-[rgba(247,243,233,0.12)]'
            "
            @click="settingsPopoverOpen = !settingsPopoverOpen"
          >
            显示设置
          </button>

          <!-- 参数浮层 -->
          <div
            v-if="settingsPopoverOpen"
            class="absolute bottom-[calc(100%+8px)] left-0 z-20 flex w-[256px] flex-col gap-3 rounded-[14px] border border-[rgba(214,184,108,0.28)] bg-[rgba(24,23,20,0.95)] p-3.5 text-[12px] text-[#F7F3E9] shadow-[0_14px_34px_rgba(0,0,0,0.48)] backdrop-blur-md"
          >
            <div class="flex items-center justify-between font-bold text-[#EBD499]">
              <span>显示设置</span>
              <button
                type="button"
                class="cursor-pointer text-[11px] text-[#9D978B] hover:text-[#FAF6EE]"
                @click="settingsPopoverOpen = false"
              >
                完成
              </button>
            </div>

            <label class="flex flex-col gap-1">
              <div class="flex justify-between text-[11.5px] text-[#CFC7B5]">
                <span>相似关联门槛</span>
                <span class="serif-num text-[#EBD499]">{{ Math.round(minSimilarity * 100) }}%</span>
              </div>
              <input
                v-model.number="minSimilarity"
                type="range"
                min="0.64"
                max="0.92"
                step="0.02"
                class="accent-[#D6B86C]"
              />
            </label>

            <div class="flex items-center justify-between gap-2">
              <span class="text-[11.5px] text-[#CFC7B5]">单屏显示数量</span>
              <div class="flex gap-1">
                <button
                  v-for="cap in [40, 60, 100]"
                  :key="cap"
                  type="button"
                  class="cursor-pointer rounded-[7px] px-2 py-0.5 text-[11px] font-semibold transition"
                  :class="
                    nodeLimit === cap
                      ? 'bg-[#D6B86C] text-[#1C1B17]'
                      : 'bg-[rgba(247,243,233,0.08)] text-[#CFC7B5] hover:bg-[rgba(247,243,233,0.16)]'
                  "
                  @click="nodeLimit = cap"
                >
                  {{ cap }}
                </button>
              </div>
            </div>

            <label class="flex cursor-pointer items-center justify-between text-[11.5px] text-[#CFC7B5]">
              <span>全景展示代表照片</span>
              <input v-model="showOverviewPhotos" type="checkbox" class="accent-[#D6B86C]" />
            </label>

            <label class="flex cursor-pointer items-center justify-between text-[11.5px] text-[#CFC7B5]">
              <span>漫游时显示主题标签</span>
              <input v-model="showConceptsInPhoto" type="checkbox" class="accent-[#D6B86C]" />
            </label>

            <label class="flex cursor-pointer items-center justify-between text-[11.5px] text-[#CFC7B5]">
              <span>仅展示待整理照片</span>
              <input v-model="onlyUnreviewed" type="checkbox" class="accent-[#D6B86C]" />
            </label>
          </div>
        </div>
      </div>

      <!-- 右下图例与统计 -->
      <div class="pointer-events-none absolute right-3.5 bottom-3.5 z-10 hidden items-center gap-3 rounded-[11px] border border-[rgba(214,184,108,0.18)] bg-[rgba(24,23,20,0.8)] px-3 py-1.5 text-[11px] text-[#CFC7B5] backdrop-blur-md xl:flex">
        <span
          v-for="fam in CONCEPT_FAMILIES"
          :key="fam.id"
          class="inline-flex items-center gap-1.5"
        >
          <i class="h-2 w-2 rounded-full" :style="{ backgroundColor: fam.color }"></i>
          <span>{{ fam.label }}</span>
        </span>
        <span v-if="graph" class="border-l border-[rgba(255,255,255,0.12)] pl-2.5 text-[#9D978B]">
          {{ graph.nodes.length }} 项 · {{ graph.edges.length }} 条连线
        </span>
      </div>

      <!-- 加载状态或未开启增强分类空态 -->
      <div
        v-if="loading && !graph"
        class="absolute inset-0 z-20 flex flex-col items-center justify-center gap-2 bg-[rgba(24,23,20,0.72)] text-[#F7F3E9] backdrop-blur-sm"
      >
        <div class="h-7 w-7 animate-spin rounded-full border-2 border-[#D6B86C] border-t-transparent"></div>
        <span class="text-[13px] text-[#CFC7B5]">正在整理照片关系网…</span>
      </div>

      <div
        v-else-if="isEmptyUnvectorized"
        class="absolute inset-0 z-20 flex items-center justify-center bg-[rgba(24,23,20,0.88)] p-6 backdrop-blur-sm"
      >
        <div class="flex max-w-[380px] flex-col items-center gap-3 rounded-[18px] border border-[rgba(214,184,108,0.28)] bg-[#22201B] p-6 text-center shadow-[0_18px_40px_rgba(0,0,0,0.45)]">
          <div class="flex h-12 w-12 items-center justify-center rounded-full bg-[rgba(214,184,108,0.14)] text-[#EBD499]">
            <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="6" cy="6" r="2.5" />
              <circle cx="18" cy="7" r="2.5" />
              <circle cx="12" cy="18" r="2.5" />
              <path d="M8.2 7.2L15.6 7.1M7.3 8.1L10.8 15.8M16.7 9.2L13.3 15.8" />
            </svg>
          </div>
          <h2 class="text-[16px] font-bold text-[#FAF6EE]">还没有开启智能识图</h2>
          <p class="text-[12.5px] leading-relaxed text-[#B8B0A0]">
            照片星图需要先识别照片里的画面内容。前往偏好设置开启「增强分类」，本地分析完成后即可自动生成。
          </p>
          <button
            type="button"
            class="mt-1 cursor-pointer rounded-[11px] bg-[var(--accent-red)] px-4 py-2 text-[12.5px] font-bold text-[#FAF6EE] transition hover:bg-[var(--accent-red-dark)]"
            @click="settingsStore.openSettings('models', 'classification-settings')"
          >
            前往偏好设置开启增强分类
          </button>
        </div>
      </div>

      <div
        v-else-if="loadError"
        class="absolute top-16 left-1/2 z-20 -translate-x-1/2 rounded-[12px] border border-[rgba(169,81,64,0.5)] bg-[rgba(40,22,19,0.92)] px-4 py-2 text-[12px] text-[#FADAD3]"
      >
        {{ loadError }}
      </div>
    </div>

    <!-- 右侧可折叠知识检视面板 -->
    <aside
      v-if="inspectorOpen"
      class="flex max-h-[280px] w-full shrink-0 flex-col gap-3 overflow-y-auto rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4 shadow-[0_6px_18px_rgba(30,29,25,0.05)] lg:max-h-none lg:w-[304px]"
      aria-label="照片星图详情面板"
    >
      <!-- 1. 未选中节点时的全景导览 -->
      <template v-if="!selectedNode">
        <div>
          <div class="flex items-center justify-between">
            <h2 class="text-[15px] font-extrabold text-[var(--ink-primary)]">照片星图</h2>
            <button
              v-if="trail.length > 1"
              type="button"
              class="cursor-pointer text-[11.5px] font-semibold text-[var(--accent-red)] hover:underline"
              @click="goHome"
            >
              返回全景
            </button>
          </div>
          <p class="mt-1 text-[12px] leading-relaxed text-[var(--ink-secondary)]">
            按画面内容把你的照片连成一张关系网：靠得越近的主题越常同时出现，点击任意主题或照片，就能顺藤摸瓜逛相册。
          </p>
        </div>

        <div v-if="graph" class="grid grid-cols-2 gap-2">
          <div class="rounded-[12px] border border-[var(--divider-light)] bg-[#F6F1E4] px-3 py-2">
            <div class="text-[11px] text-[var(--ink-muted)]">已收录照片</div>
            <div class="serif-num mt-0.5 text-[16px] text-[var(--ink-primary)]">
              {{ graph.vectorizedCount.toLocaleString() }}
            </div>
          </div>
          <div class="rounded-[12px] border border-[var(--divider-light)] bg-[#F6F1E4] px-3 py-2">
            <div class="text-[11px] text-[var(--ink-muted)]">涵盖主题</div>
            <div class="serif-num mt-0.5 text-[16px] text-[var(--ink-primary)]">
              {{ graph.activeConcepts }}
            </div>
          </div>
        </div>

        <div class="flex flex-col gap-2">
          <div class="text-[12px] font-bold text-[var(--ink-primary)]">热门主题快速进入</div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="c in conceptNodes.slice(0, 14)"
              :key="c.id"
              type="button"
              class="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:border-[var(--accent-gold)] hover:bg-[#F3EBD8]"
              @click="exploreNode(c)"
            >
              <i
                class="h-2 w-2 rounded-full"
                :style="{ backgroundColor: getConceptFamily(c.tagKey).color }"
              ></i>
              <span>{{ c.label }}</span>
              <span class="serif-num text-[10.5px] text-[var(--ink-muted)]">{{ c.count }}</span>
            </button>
          </div>
        </div>

        <div class="mt-auto rounded-[12px] border border-[var(--divider-light)] bg-[#F7F2E6] p-3 text-[11.5px] leading-relaxed text-[var(--ink-secondary)]">
          <div class="mb-1 font-bold text-[var(--ink-primary)]">交互手势</div>
          <div>• 单击圆圈：查看详情并高亮相关照片</div>
          <div>• 双击圆圈：进入该主题或以图漫游</div>
          <div>• 滚轮缩放 / 拖动画布 / 拖拽调整位置</div>
        </div>
      </template>

      <!-- 2. 选中概念节点 -->
      <template v-else-if="selectedNode.kind === 'concept'">
        <div class="flex items-start justify-between gap-2">
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span
                class="h-3 w-3 shrink-0 rounded-full"
                :style="{ backgroundColor: getConceptFamily(selectedNode.tagKey).color }"
              ></span>
              <h2 class="truncate text-[16px] font-extrabold text-[var(--ink-primary)]">
                {{ selectedNode.label }}
              </h2>
              <span
                v-if="isFocusedConcept"
                class="shrink-0 rounded-full bg-[#EFE6CE] px-2 py-0.5 text-[10.5px] font-bold text-[#7A5E21]"
              >
                当前主题
              </span>
            </div>
            <p class="mt-1 text-[12px] text-[var(--ink-muted)]">
              {{ selectedNode.count.toLocaleString() }} 张照片 · {{ formatBytes(selectedNode.totalBytes) }}
            </p>
          </div>
          <button
            type="button"
            class="cursor-pointer rounded-[8px] px-2 py-1 text-[11px] font-semibold text-[var(--ink-muted)] hover:bg-[#EFE9DA] hover:text-[var(--ink-primary)]"
            @click="selectedNode = null; engine?.setSelectedId(null)"
          >
            取消
          </button>
        </div>

        <div class="grid grid-cols-2 gap-2">
          <button
            v-if="isFocusedConcept"
            type="button"
            class="cursor-pointer rounded-[11px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-2 text-[12px] font-bold text-[var(--ink-primary)] transition hover:bg-[#EFE9DA]"
            @click="goHome"
          >
            返回全景星图
          </button>
          <button
            v-else
            type="button"
            class="cursor-pointer rounded-[11px] bg-[var(--card-dark)] px-3 py-2 text-[12px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--card-dark-hover)]"
            @click="exploreNode(selectedNode)"
          >
            展开此主题
          </button>
          <button
            v-if="selectedNode.tagKey"
            type="button"
            class="cursor-pointer rounded-[11px] bg-[var(--accent-red)] px-3 py-2 text-[12px] font-bold text-[#FAF6EE] transition hover:bg-[var(--accent-red-dark)]"
            @click="openTopicCleanup(selectedNode.tagKey, selectedNode.label)"
          >
            整理此分类
          </button>
        </div>

        <div v-if="selectedRelatedConcepts.length > 0" class="flex flex-col gap-1.5">
          <div class="text-[12px] font-bold text-[var(--ink-primary)]">相关主题</div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="rel in selectedRelatedConcepts"
              :key="rel.node.id"
              type="button"
              class="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:border-[var(--accent-gold)]"
              @click="exploreNode(rel.node)"
            >
              <span>{{ rel.node.label }}</span>
              <span class="text-[10.5px] text-[var(--ink-muted)]">
                {{ Math.round(rel.weight * 100) }}%
              </span>
            </button>
          </div>
        </div>

        <div v-if="selectedConceptSamples.length > 0" class="flex flex-col gap-2">
          <div class="flex items-center justify-between text-[12px] font-bold text-[var(--ink-primary)]">
            <span>这个主题的代表照片</span>
            <span class="text-[11px] font-normal text-[var(--ink-muted)]">双击可漫游</span>
          </div>
          <div class="grid grid-cols-3 gap-1.5">
            <button
              v-for="item in selectedConceptSamples"
              :key="item.id"
              type="button"
              class="group relative aspect-square cursor-pointer overflow-hidden rounded-[9px] border border-[var(--card-border)] bg-[#23211C]"
              :title="item.filename"
              @click="openAssetLightbox(item, selectedConceptSamples)"
              @dblclick.stop="explorePhoto(item.id, item.filename)"
            >
              <ThumbImage :src="item.thumbUrl" :alt="item.filename" compact />
            </button>
          </div>
        </div>
      </template>

      <!-- 3. 选中照片节点 -->
      <template v-else-if="selectedNode.asset">
        <div class="flex items-start justify-between gap-2">
          <div class="min-w-0">
            <div class="flex items-center gap-1.5">
              <h2 class="truncate text-[14.5px] font-extrabold text-[var(--ink-primary)]" :title="selectedNode.asset.filename">
                {{ selectedNode.asset.filename }}
              </h2>
              <span
                v-if="isFocusedPhoto"
                class="shrink-0 rounded-full bg-[#EFE6CE] px-2 py-0.5 text-[10.5px] font-bold text-[#7A5E21]"
              >
                当前中心
              </span>
            </div>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
              {{ formatDateTime(selectedNode.asset.takenAt) }} · {{ formatBytes(selectedNode.asset.fileSize) }}
            </p>
          </div>
          <button
            type="button"
            class="cursor-pointer rounded-[8px] px-2 py-1 text-[11px] font-semibold text-[var(--ink-muted)] hover:bg-[#EFE9DA] hover:text-[var(--ink-primary)]"
            @click="selectedNode = null; engine?.setSelectedId(null)"
          >
            取消
          </button>
        </div>

        <div
          class="relative aspect-[4/3] w-full cursor-pointer overflow-hidden rounded-[12px] border border-[var(--card-border)] bg-[#1C1B17]"
          @click="openAssetLightbox(selectedNode.asset, selectedPhotoNeighbors.map((x) => x.node.asset!))"
        >
          <AssetPreview
            :key="selectedNode.asset.id"
            :asset="selectedNode.asset"
            @zoom="openAssetLightbox(selectedNode.asset, selectedPhotoNeighbors.map((x) => x.node.asset!))"
          />
          <span class="pointer-events-none absolute right-2 bottom-2 rounded-full bg-[rgba(24,23,20,0.78)] px-2.5 py-0.5 text-[10.5px] font-semibold text-[#FAF6EE]">
            点击放大预览
          </span>
        </div>

        <div class="grid grid-cols-2 gap-1.5 text-[11.5px] text-[var(--ink-secondary)]">
          <div class="rounded-[9px] bg-[#F5F0E3] px-2.5 py-1.5">
            分辨率：<strong class="text-[var(--ink-primary)]">{{ formatResolution(selectedNode.asset.width, selectedNode.asset.height) }}</strong>
          </div>
          <div class="rounded-[9px] bg-[#F5F0E3] px-2.5 py-1.5">
            综合评分：<strong class="serif-num text-[var(--ink-primary)]">{{ selectedNode.asset.overallScore != null ? `${selectedNode.asset.overallScore.toFixed(1)}分` : "—" }}</strong>
          </div>
        </div>

        <div v-if="selectedNode.asset.contentTags?.length" class="flex flex-wrap gap-1.5">
          <button
            v-for="tag in selectedNode.asset.contentTags"
            :key="tag"
            type="button"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--ink-primary)] transition hover:border-[var(--accent-gold)]"
            @click="exploreTopic(tag)"
          >
            # {{ contentTagLabels[tag] ?? tag }}
          </button>
        </div>

        <div class="grid grid-cols-2 gap-2">
          <button
            v-if="isFocusedPhoto"
            type="button"
            class="cursor-pointer rounded-[11px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-2 text-[12px] font-bold text-[var(--ink-primary)] transition hover:bg-[#EFE9DA]"
            @click="goHome"
          >
            返回全景星图
          </button>
          <button
            v-else
            type="button"
            class="cursor-pointer rounded-[11px] bg-[var(--card-dark)] px-3 py-2 text-[12px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--card-dark-hover)]"
            @click="explorePhoto(selectedNode.asset.id, selectedNode.asset.filename)"
          >
            设为探索中心
          </button>
          <button
            type="button"
            class="cursor-pointer rounded-[11px] border border-[rgba(169,81,64,0.35)] bg-[#FDF3F0] px-3 py-2 text-[12px] font-bold text-[var(--accent-red)] transition hover:bg-[#FAE6E0]"
            @click="handleTrashAsset(selectedNode.asset)"
          >
            移入{{ settingsStore.trashName }}
          </button>
        </div>

        <button
          v-if="selectedNode.asset.sourceType === 'local'"
          type="button"
          class="cursor-pointer rounded-[10px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#F1EADB]"
          @click="library.revealAssetInFinder(selectedNode.asset)"
        >
          在{{ settingsStore.fileManagerName }}中显示原文件
        </button>

        <div v-if="selectedPhotoNeighbors.length > 0" class="flex flex-col gap-2 pt-1">
          <div class="text-[12px] font-bold text-[var(--ink-primary)]">相似照片（{{ selectedPhotoNeighbors.length }}）</div>
          <div class="flex flex-col gap-1.5">
            <button
              v-for="item in selectedPhotoNeighbors"
              :key="item.node.id"
              type="button"
              class="flex cursor-pointer items-center gap-2.5 rounded-[10px] border border-[var(--divider-light)] bg-[#FAF6EC] p-1.5 text-left transition hover:border-[var(--accent-gold)]"
              @click="selectSearchMatch(item.node)"
              @dblclick.stop="exploreNode(item.node)"
            >
              <div class="h-10 w-10 shrink-0 overflow-hidden rounded-[7px] bg-[#23211C]">
                <ThumbImage :src="item.node.asset!.thumbUrl" :alt="item.node.label" compact />
              </div>
              <div class="min-w-0 flex-1">
                <div class="truncate text-[11.5px] font-semibold text-[var(--ink-primary)]">
                  {{ item.node.label }}
                </div>
                <div class="mt-1 flex items-center gap-2">
                  <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-[#E5DDCC]">
                    <div
                      class="h-full rounded-full bg-[var(--accent-gold-bar)]"
                      :style="{ width: `${Math.round(item.weight * 100)}%` }"
                    ></div>
                  </div>
                  <span class="serif-num text-[10.5px] text-[var(--ink-muted)]">
                    {{ Math.round(item.weight * 100) }}%
                  </span>
                </div>
              </div>
            </button>
          </div>
        </div>
      </template>
    </aside>
  </section>
</template>
