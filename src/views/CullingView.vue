<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  fetchCullingAssets,
  invokeCleanupCullingRejects,
  invokeExportCullingXmp,
  invokeRevealInFinder,
  invokeRunFolderCulling,
  invokeUpdateAssetCulling
} from "@/api/commands";
import KuroSelect, { type KuroSelectOption } from "@/components/common/KuroSelect.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
import type {
  CullingAssetDto,
  CullingSummaryDto,
  PhotoThemeKey
} from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();

const themeLabels: Record<PhotoThemeKey, string> = {
  portrait: "人像",
  landscape: "风光",
  animal: "动物",
  night: "夜景",
  food: "静物美食",
  general: "通用"
};

const themePresetOptions: KuroSelectOption<"auto" | PhotoThemeKey>[] = [
  { value: "auto", label: "自动识别", description: "按人脸与画面标签自动匹配标准" },
  { value: "portrait", label: "人像", description: "保护大光圈虚化，聚焦眼部与主体锐度" },
  { value: "landscape", label: "风光", description: "兼顾全图锐度与高光保留" },
  { value: "animal", label: "动物生态", description: "偏重主体抓拍清晰度" },
  { value: "night", label: "夜景", description: "放宽暗部阈值，避免误判废片" },
  { value: "food", label: "静物美食", description: "均衡质感锐度与曝光" }
];

const sortByOptions: KuroSelectOption<"date_desc" | "date_asc" | "rating_desc" | "sharpness_desc" | "filename_asc">[] = [
  { value: "date_desc", label: "拍摄时间 ↓" },
  { value: "date_asc", label: "拍摄时间 ↑" },
  { value: "rating_desc", label: "星级优先" },
  { value: "sharpness_desc", label: "主体锐度优先" },
  { value: "filename_asc", label: "文件名" }
];

const assetThemeOptions: KuroSelectOption<PhotoThemeKey>[] = [
  { value: "portrait", label: "人像" },
  { value: "landscape", label: "风光" },
  { value: "animal", label: "动物" },
  { value: "night", label: "夜景" },
  { value: "food", label: "静物美食" },
  { value: "general", label: "通用" }
];

const themeFilterOptions = computed<KuroSelectOption<"all" | PhotoThemeKey>[]>(() => [
  { value: "all", label: "全部题材" },
  { value: "portrait", label: "人像", badge: summary.value.portraitCount },
  { value: "landscape", label: "风光", badge: summary.value.landscapeCount },
  { value: "animal", label: "动物", badge: summary.value.animalCount },
  { value: "night", label: "夜景", badge: summary.value.nightCount },
  { value: "food", label: "静物美食" },
  { value: "general", label: "通用" }
]);

const items = ref<CullingAssetDto[]>([]);
const totalCount = ref(0);
const summary = ref<CullingSummaryDto>({
  totalCount: 0,
  rawCount: 0,
  culledCount: 0,
  picksCount: 0,
  rejectsCount: 0,
  rejectBytes: 0,
  star5Count: 0,
  star4Count: 0,
  star3Count: 0,
  star2Count: 0,
  star1Count: 0,
  unratedCount: 0,
  portraitCount: 0,
  landscapeCount: 0,
  animalCount: 0,
  nightCount: 0,
  otherThemeCount: 0
});

const loading = ref(false);
const runningCulling = ref(false);
const exportingXmp = ref(false);
const cleaningRejects = ref(false);
const cleanupConfirmOpen = ref(false);
const includeRawJpgPairs = ref(true);

const viewMode = ref<"loupe" | "grid">("loupe");
const zoomed = ref(false);
const zoomOriginX = ref(50);
const zoomOriginY = ref(50);
const activeIndex = ref(0);
const filmstripRef = ref<HTMLElement | null>(null);

const filterMode = ref<"all" | "picks" | "rejects" | "star5" | "star4plus" | "star3plus" | "unrated">("all");
const themeFilter = ref<"all" | PhotoThemeKey>("all");
const themePreset = ref<"auto" | PhotoThemeKey>("auto");
const onlyRaw = ref(false);
const sortBy = ref<"date_desc" | "date_asc" | "rating_desc" | "sharpness_desc" | "filename_asc">("date_desc");

const currentAsset = computed<CullingAssetDto | null>(() => {
  if (items.value.length === 0) return null;
  const idx = Math.min(Math.max(activeIndex.value, 0), items.value.length - 1);
  return items.value[idx] ?? null;
});

function adjustRatingBucket(s: CullingSummaryDto, rating: number, delta: number) {
  if (rating === 5) s.star5Count = Math.max(0, s.star5Count + delta);
  else if (rating === 4) s.star4Count = Math.max(0, s.star4Count + delta);
  else if (rating === 3) s.star3Count = Math.max(0, s.star3Count + delta);
  else if (rating === 2) s.star2Count = Math.max(0, s.star2Count + delta);
  else if (rating === 1) s.star1Count = Math.max(0, s.star1Count + delta);
  else s.unratedCount = Math.max(0, s.unratedCount + delta);
}

function adjustThemeBucket(s: CullingSummaryDto, theme: PhotoThemeKey, delta: number) {
  if (theme === "portrait") s.portraitCount = Math.max(0, s.portraitCount + delta);
  else if (theme === "landscape") s.landscapeCount = Math.max(0, s.landscapeCount + delta);
  else if (theme === "animal") s.animalCount = Math.max(0, s.animalCount + delta);
  else if (theme === "night") s.nightCount = Math.max(0, s.nightCount + delta);
  else s.otherThemeCount = Math.max(0, s.otherThemeCount + delta);
}

function adjustPickBucket(s: CullingSummaryDto, flag: number, fileSize: number, delta: number) {
  if (flag > 0) s.picksCount = Math.max(0, s.picksCount + delta);
  else if (flag < 0) {
    s.rejectsCount = Math.max(0, s.rejectsCount + delta);
    s.rejectBytes = Math.max(0, s.rejectBytes + delta * fileSize);
  }
}

function assetMatchesCurrentFilter(asset: CullingAssetDto): boolean {
  if (themeFilter.value !== "all" && asset.photoTheme !== themeFilter.value) return false;
  switch (filterMode.value) {
    case "picks":
      return asset.pickFlag > 0;
    case "rejects":
      return asset.pickFlag < 0;
    case "star5":
      return asset.effectiveRating === 5;
    case "star4plus":
      return asset.effectiveRating >= 4;
    case "star3plus":
      return asset.effectiveRating >= 3;
    case "unrated":
      return asset.effectiveRating === 0;
    default:
      return true;
  }
}

interface PruneSnapshot {
  index: number;
  prevActiveIndex: number;
}

const pendingMutationByAsset = new Map<number, Promise<void>>();
const mutationSeqByAsset = new Map<number, number>();

function nextMutationSeq(assetId: number): number {
  const next = (mutationSeqByAsset.get(assetId) ?? 0) + 1;
  mutationSeqByAsset.set(assetId, next);
  return next;
}

function isLatestMutation(assetId: number, seq: number): boolean {
  return mutationSeqByAsset.get(assetId) === seq;
}

function enqueueAssetMutation(assetId: number, task: () => Promise<void>): Promise<void> {
  const prev = pendingMutationByAsset.get(assetId) ?? Promise.resolve();
  const next = prev
    .catch(() => undefined)
    .then(task)
    .finally(() => {
      if (pendingMutationByAsset.get(assetId) === next) {
        pendingMutationByAsset.delete(assetId);
      }
    });
  pendingMutationByAsset.set(assetId, next);
  return next;
}

function pruneIfFilteredOut(asset: CullingAssetDto): PruneSnapshot | null {
  if (assetMatchesCurrentFilter(asset)) return null;
  const idx = items.value.findIndex((i) => i.id === asset.id);
  if (idx < 0) return null;
  const prevActiveIndex = activeIndex.value;
  if (idx === prevActiveIndex) {
    zoomed.value = false;
  }
  items.value.splice(idx, 1);
  totalCount.value = Math.max(0, totalCount.value - 1);
  if (activeIndex.value >= items.value.length) {
    activeIndex.value = Math.max(0, items.value.length - 1);
  }
  return { index: idx, prevActiveIndex };
}

function restorePrunedAsset(asset: CullingAssetDto, snapshot: PruneSnapshot | null) {
  if (!snapshot) return;
  if (!items.value.some((i) => i.id === asset.id)) {
    const insertAt = Math.min(Math.max(0, snapshot.index), items.value.length);
    items.value.splice(insertAt, 0, asset);
    totalCount.value += 1;
    activeIndex.value = Math.min(snapshot.prevActiveIndex, Math.max(0, items.value.length - 1));
  }
}

async function loadAssets(keepAssetId?: number) {
  loading.value = true;
  try {
    const page = await fetchCullingAssets({
      sourceRoot: library.cullingScope.sourceRoot,
      relDir: library.cullingScope.relDir,
      includeSubfolders: true,
      filterMode: filterMode.value,
      theme: themeFilter.value,
      onlyRaw: onlyRaw.value,
      sortBy: sortBy.value,
      limit: 500,
      offset: 0
    });
    items.value = page.items;
    totalCount.value = page.totalCount;
    summary.value = page.summary;
    if (keepAssetId !== undefined) {
      const found = page.items.findIndex((i) => i.id === keepAssetId);
      activeIndex.value = found >= 0 ? found : Math.min(activeIndex.value, Math.max(0, page.items.length - 1));
    } else {
      activeIndex.value = Math.min(activeIndex.value, Math.max(0, page.items.length - 1));
    }
  } catch (err) {
    library.showToast(`加载选片列表失败：${String(err)}`);
  } finally {
    loading.value = false;
  }
}

async function handleRunAutoCulling() {
  if (runningCulling.value) return;
  runningCulling.value = true;
  try {
    const res = await invokeRunFolderCulling({
      sourceRoot: library.cullingScope.sourceRoot,
      relDir: library.cullingScope.relDir,
      includeSubfolders: true,
      themePreset: themePreset.value,
      onlyUnrated: false,
      limit: 1500
    });
    await loadAssets(currentAsset.value?.id);
    library.showToast(
      `自动选片完成（${(res.elapsedMs / 1000).toFixed(1)}s）：处理 ${res.processedCount} 张 · 5★ ${res.star5Count} · 4★ ${res.star4Count} · 废片 ${res.rejectCount}`
    );
  } catch (err) {
    library.showToast(`自动选片失败：${String(err)}`);
  } finally {
    runningCulling.value = false;
  }
}

async function applyRating(asset: CullingAssetDto, rating: number) {
  const seq = nextMutationSeq(asset.id);
  const prevAiRating = asset.aiRating;
  const wasUnculled = prevAiRating === null;
  const prevRating = asset.effectiveRating;
  const prevUserRating = asset.userRating;
  const prevFlag = asset.pickFlag;
  const nextFlag =
    rating === 0
      ? prevFlag > 0
        ? 0
        : prevFlag
      : rating >= 4
        ? 1
        : prevFlag < 0
          ? 0
          : prevFlag;

  // 乐观更新当前条目与顶部统计计数，避免连续按键触发全量重载与焦点跳动
  if (wasUnculled) {
    asset.aiRating = 0;
    summary.value.culledCount += 1;
  }
  if (prevRating !== rating) {
    adjustRatingBucket(summary.value, prevRating, -1);
    adjustRatingBucket(summary.value, rating, 1);
  }
  if (prevFlag !== nextFlag) {
    adjustPickBucket(summary.value, prevFlag, asset.fileSize, -1);
    adjustPickBucket(summary.value, nextFlag, asset.fileSize, 1);
  }
  asset.userRating = rating;
  asset.effectiveRating = rating;
  asset.pickFlag = nextFlag;
  const pruned = pruneIfFilteredOut(asset);

  await enqueueAssetMutation(asset.id, async () => {
    try {
      await invokeUpdateAssetCulling([asset.id], {
        userRating: rating,
        pickFlag: nextFlag
      });
    } catch (err) {
      if (isLatestMutation(asset.id, seq)) {
        // 回滚乐观状态与列表位置
        if (wasUnculled) {
          asset.aiRating = null;
          summary.value.culledCount = Math.max(0, summary.value.culledCount - 1);
        }
        if (prevRating !== rating) {
          adjustRatingBucket(summary.value, rating, -1);
          adjustRatingBucket(summary.value, prevRating, 1);
        }
        if (prevFlag !== nextFlag) {
          adjustPickBucket(summary.value, nextFlag, asset.fileSize, -1);
          adjustPickBucket(summary.value, prevFlag, asset.fileSize, 1);
        }
        asset.userRating = prevUserRating;
        asset.effectiveRating = prevRating;
        asset.pickFlag = prevFlag;
        restorePrunedAsset(asset, pruned);
      }
      library.showToast(`更新星级失败：${String(err)}`);
    }
  });
}

async function applyPickFlag(asset: CullingAssetDto, flag: -1 | 0 | 1) {
  const seq = nextMutationSeq(asset.id);
  const prevAiRating = asset.aiRating;
  const wasUnculled = prevAiRating === null;
  const prevRating = asset.effectiveRating;
  const prevUserRating = asset.userRating;
  const prevFlag = asset.pickFlag;
  const nextRating = flag < 0 ? 1 : prevRating;

  if (wasUnculled) {
    asset.aiRating = 0;
    summary.value.culledCount += 1;
  }
  if (prevFlag !== flag) {
    adjustPickBucket(summary.value, prevFlag, asset.fileSize, -1);
    adjustPickBucket(summary.value, flag, asset.fileSize, 1);
  }
  if (prevRating !== nextRating) {
    adjustRatingBucket(summary.value, prevRating, -1);
    adjustRatingBucket(summary.value, nextRating, 1);
  }
  asset.pickFlag = flag;
  if (flag < 0) {
    asset.userRating = 1;
    asset.effectiveRating = 1;
  } else {
    asset.userRating = prevUserRating;
    asset.effectiveRating = nextRating;
  }
  const pruned = pruneIfFilteredOut(asset);

  await enqueueAssetMutation(asset.id, async () => {
    try {
      await invokeUpdateAssetCulling([asset.id], {
        pickFlag: flag,
        userRating: flag < 0 ? 1 : undefined
      });
    } catch (err) {
      if (isLatestMutation(asset.id, seq)) {
        if (wasUnculled) {
          asset.aiRating = null;
          summary.value.culledCount = Math.max(0, summary.value.culledCount - 1);
        }
        if (prevFlag !== flag) {
          adjustPickBucket(summary.value, flag, asset.fileSize, -1);
          adjustPickBucket(summary.value, prevFlag, asset.fileSize, 1);
        }
        if (prevRating !== nextRating) {
          adjustRatingBucket(summary.value, nextRating, -1);
          adjustRatingBucket(summary.value, prevRating, 1);
        }
        asset.pickFlag = prevFlag;
        asset.userRating = prevUserRating;
        asset.effectiveRating = prevRating;
        restorePrunedAsset(asset, pruned);
      }
      library.showToast(`更新留用/废片标记失败：${String(err)}`);
    }
  });
}

async function applyTheme(asset: CullingAssetDto, theme: PhotoThemeKey) {
  const prevTheme = asset.photoTheme;
  if (prevTheme === theme) return;

  const seq = nextMutationSeq(asset.id);
  const prevAiRating = asset.aiRating;
  const wasUnculled = prevAiRating === null;

  if (wasUnculled) {
    asset.aiRating = 0;
    summary.value.culledCount += 1;
  }
  adjustThemeBucket(summary.value, prevTheme, -1);
  adjustThemeBucket(summary.value, theme, 1);
  asset.photoTheme = theme;
  const pruned = pruneIfFilteredOut(asset);

  await enqueueAssetMutation(asset.id, async () => {
    try {
      await invokeUpdateAssetCulling([asset.id], { photoTheme: theme });
    } catch (err) {
      if (isLatestMutation(asset.id, seq)) {
        if (wasUnculled) {
          asset.aiRating = null;
          summary.value.culledCount = Math.max(0, summary.value.culledCount - 1);
        }
        adjustThemeBucket(summary.value, theme, -1);
        adjustThemeBucket(summary.value, prevTheme, 1);
        asset.photoTheme = prevTheme;
        restorePrunedAsset(asset, pruned);
      }
      library.showToast(`更新题材失败：${String(err)}`);
    }
  });
}

async function handleRevealCurrent() {
  const asset = currentAsset.value;
  if (!asset) return;
  if (asset.sourceType !== "local") {
    library.showToast("系统相册项目暂不支持在文件管理器中直接定位");
    return;
  }
  try {
    await invokeRevealInFinder(asset.externalId);
  } catch (err) {
    library.showToast(`定位文件失败：${String(err)}`);
  }
}

async function handleExportXmp() {
  if (exportingXmp.value) return;
  exportingXmp.value = true;
  try {
    const res = await invokeExportCullingXmp({
      sourceRoot: library.cullingScope.sourceRoot,
      relDir: library.cullingScope.relDir,
      includeSubfolders: true,
      minRating: 1,
      includeRejects: true
    });
    library.showToast(
      `已导出 ${res.exportedCount} 个标准 .xmp 文件（Lightroom / Capture One 可直接读取）`
    );
    await loadAssets(currentAsset.value?.id);
  } catch (err) {
    library.showToast(`导出 XMP 失败：${String(err)}`);
  } finally {
    exportingXmp.value = false;
  }
}

async function handleConfirmCleanupRejects() {
  if (cleaningRejects.value) return;
  cleaningRejects.value = true;
  try {
    const res = await invokeCleanupCullingRejects({
      sourceRoot: library.cullingScope.sourceRoot,
      relDir: library.cullingScope.relDir,
      includeSubfolders: true,
      includeRawJpgPairs: includeRawJpgPairs.value
    });
    cleanupConfirmOpen.value = false;
    await library.refreshFromBackend(true);
    await loadAssets();
    const pairText =
      res.pairedExtraCount > 0 ? `（含联动配对 ${res.pairedExtraCount} 个）` : "";
    library.showToast(
      `已移入${settingsStore.trashName} ${res.deletedCount} 项废片${pairText}，释放 ${formatBytes(res.freedBytes)}`
    );
  } catch (err) {
    library.showToast(`清理废片失败：${String(err)}`);
  } finally {
    cleaningRejects.value = false;
  }
}

const hasStudioSources = computed(() =>
  library.scanSources.some((s) => (s.sourceRole ?? "daily") === "studio")
);

const studioSourcesKey = computed(() =>
  library.scanSources
    .filter((s) => (s.sourceRole ?? "daily") === "studio")
    .map((s) => s.pathOrId)
    .sort()
    .join("|")
);

function resetScopeToAll() {
  library.openFolderForCulling({
    sourceRoot: null,
    relDir: null,
    displayName: "全部摄影目录"
  });
}

function resetFilters() {
  filterMode.value = "all";
  themeFilter.value = "all";
  onlyRaw.value = false;
}

function stepPhoto(delta: number) {
  if (items.value.length === 0) return;
  const next = activeIndex.value + delta;
  if (next >= 0 && next < items.value.length) {
    activeIndex.value = next;
    zoomed.value = false;
  }
}

function updateZoomOriginFromEvent(e: MouseEvent) {
  const target = e.currentTarget as HTMLElement | null;
  if (!target) return;
  const rect = target.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const x = ((e.clientX - rect.left) / rect.width) * 100;
  const y = ((e.clientY - rect.top) / rect.height) * 100;
  zoomOriginX.value = Math.min(100, Math.max(0, x));
  zoomOriginY.value = Math.min(100, Math.max(0, y));
}

function handleStageClick(e: MouseEvent) {
  if (!zoomed.value) {
    updateZoomOriginFromEvent(e);
    zoomed.value = true;
  } else {
    zoomed.value = false;
  }
}

function handleStageMouseMove(e: MouseEvent) {
  if (!zoomed.value) return;
  updateZoomOriginFromEvent(e);
}

function scrollActiveThumbIntoView() {
  void nextTick(() => {
    const container = filmstripRef.value;
    if (!container) return;
    const activeBtn = container.querySelector<HTMLElement>('[data-active="true"]');
    activeBtn?.scrollIntoView({ inline: "center", block: "nearest", behavior: "smooth" });
  });
}

function handleKeyDown(e: KeyboardEvent) {
  if (library.activeView !== "culling") return;
  if (e.defaultPrevented || e.isComposing) return;
  const higherModalOpen =
    settingsStore.settingsModalOpen ||
    settingsStore.scanSourceModalOpen ||
    cleanup.modalOpen ||
    lightbox.isOpen;
  if (higherModalOpen) return;
  if (cleanupConfirmOpen.value) {
    if (e.key === "Escape" && !cleaningRejects.value) {
      e.preventDefault();
      cleanupConfirmOpen.value = false;
    }
    return;
  }
  const tag = (e.target as HTMLElement | null)?.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
  if (e.metaKey || e.ctrlKey || e.altKey) return;

  const asset = currentAsset.value;
  if (!asset) return;

  if (e.key === "ArrowRight") {
    e.preventDefault();
    stepPhoto(1);
  } else if (e.key === "ArrowLeft") {
    e.preventDefault();
    stepPhoto(-1);
  } else if (e.key === " ") {
    e.preventDefault();
    zoomed.value = !zoomed.value;
    if (zoomed.value) {
      zoomOriginX.value = 50;
      zoomOriginY.value = 50;
    }
  } else if (e.key >= "0" && e.key <= "5") {
    e.preventDefault();
    void applyRating(asset, Number(e.key));
  } else if (e.key === "p" || e.key === "P") {
    e.preventDefault();
    void applyPickFlag(asset, 1);
  } else if (e.key === "x" || e.key === "X") {
    e.preventDefault();
    void applyPickFlag(asset, -1);
  } else if (e.key === "u" || e.key === "U") {
    e.preventDefault();
    void applyPickFlag(asset, 0);
  }
}

watch([activeIndex, viewMode], ([, mode]) => {
  if (mode === "loupe") {
    scrollActiveThumbIntoView();
  }
});

watch(
  [
    () => library.cullingScope.sourceRoot,
    () => library.cullingScope.relDir,
    studioSourcesKey,
    filterMode,
    themeFilter,
    onlyRaw,
    sortBy
  ],
  () => {
    activeIndex.value = 0;
    zoomed.value = false;
    void loadAssets();
  }
);

onMounted(() => {
  window.addEventListener("keydown", handleKeyDown);
  void loadAssets();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeyDown);
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-2">
    <!-- 紧凑双行工具栏（目录操作 + 筛选切换合并至单一卡片，为看图舞台留出最大单屏空间） -->
    <div class="flex shrink-0 flex-col gap-2 rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-2.5">
      <!-- 第一行：目录范围与核心动作 -->
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-0.5 text-[12px] font-bold text-[var(--ink-primary)]">
            目录：{{ library.cullingScope.displayName }}
          </span>
          <button
            type="button"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-0.5 text-[11.5px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
            @click="library.setActiveView('folders')"
          >
            切换文件夹
          </button>
          <button
            v-if="library.cullingScope.sourceRoot"
            type="button"
            class="cursor-pointer rounded-full px-2 py-0.5 text-[11.5px] font-semibold text-[var(--ink-muted)] hover:text-[var(--ink-primary)]"
            @click="resetScopeToAll"
          >
            全部摄影目录
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <KuroSelect
            :model-value="themePreset"
            :options="themePresetOptions"
            prefix="题材"
            variant="pill"
            :menu-min-width="220"
            title="自动选片时使用的题材评判预设"
            @update:model-value="(val) => (themePreset = val as 'auto' | PhotoThemeKey)"
          />

          <button
            type="button"
            :disabled="runningCulling"
            class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3.5 py-1 text-[12px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90 disabled:opacity-50"
            @click="handleRunAutoCulling"
          >
            {{ runningCulling ? "正在分析评星…" : "AI 自动评星与筛废片" }}
          </button>

          <button
            type="button"
            :disabled="exportingXmp || summary.culledCount === 0"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-45"
            @click="handleExportXmp"
          >
            {{ exportingXmp ? "导出中…" : "导出 XMP" }}
          </button>

          <button
            type="button"
            :disabled="summary.rejectsCount === 0"
            class="cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-1 text-[11.5px] font-bold text-[var(--accent-red)] hover:bg-[#F5E0D9] disabled:opacity-45"
            @click="cleanupConfirmOpen = true"
          >
            清理废片 ({{ summary.rejectsCount }})
          </button>
        </div>
      </div>

      <!-- 第二行：星级筛选、RAW/题材/排序与视图切换 -->
      <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--divider-light)] pt-2">
        <div class="flex flex-wrap items-center gap-1">
          <button
            v-for="pill in [
              { id: 'all', label: '全部', count: summary.totalCount },
              { id: 'picks', label: '留用', count: summary.picksCount },
              { id: 'rejects', label: '废片', count: summary.rejectsCount },
              { id: 'star5', label: '5★', count: summary.star5Count },
              { id: 'star4plus', label: '4★+', count: summary.star5Count + summary.star4Count },
              { id: 'star3plus', label: '3★+', count: summary.star5Count + summary.star4Count + summary.star3Count },
              { id: 'unrated', label: '未评级', count: summary.unratedCount }
            ] as const"
            :key="pill.id"
            type="button"
            class="cursor-pointer rounded-full px-2.5 py-0.5 text-[11.5px] font-bold transition"
            :class="
              filterMode === pill.id
                ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                : 'bg-[#FAF6EC] text-[var(--ink-secondary)] hover:bg-[#EFE8D8]'
            "
            @click="filterMode = pill.id"
          >
            {{ pill.label }} <span class="opacity-75">{{ pill.count }}</span>
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <label class="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-0.5 text-[11.5px] font-semibold text-[var(--ink-primary)]">
            <input v-model="onlyRaw" type="checkbox" class="accent-[#24221D]" />
            <span>仅 RAW ({{ summary.rawCount }})</span>
          </label>

          <KuroSelect
            :model-value="themeFilter"
            :options="themeFilterOptions"
            variant="pill"
            :menu-min-width="168"
            @update:model-value="(val) => (themeFilter = val as 'all' | PhotoThemeKey)"
          />

          <KuroSelect
            :model-value="sortBy"
            :options="sortByOptions"
            variant="pill"
            :menu-min-width="156"
            @update:model-value="(val) => (sortBy = val as 'date_desc' | 'date_asc' | 'rating_desc' | 'sharpness_desc' | 'filename_asc')"
          />

          <div class="flex overflow-hidden rounded-full border border-[var(--card-border)] bg-[#FAF6EC] p-0.5 text-[11px] font-bold">
            <button
              type="button"
              class="cursor-pointer rounded-full px-2.5 py-0.5"
              :class="viewMode === 'loupe' ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]' : 'text-[var(--ink-secondary)]'"
              @click="viewMode = 'loupe'"
            >
              大图选片
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-full px-2.5 py-0.5"
              :class="viewMode === 'grid' ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]' : 'text-[var(--ink-secondary)]'"
              @click="viewMode = 'grid'"
            >
              网格总览
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- 空状态 -->
    <div
      v-if="!loading && items.length === 0"
      class="flex min-h-0 flex-1 flex-col items-center justify-center rounded-[20px] border border-dashed border-[#D3C8B2] bg-[var(--card-light)] px-6 py-12 text-center"
    >
      <template v-if="!hasStudioSources && summary.totalCount === 0">
        <div class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
          尚未设置摄影目录
        </div>
        <div class="mt-1.5 max-w-[460px] text-[13px] leading-relaxed text-[var(--ink-muted)]">
          摄影选片仅展示标记为「摄影目录」的文件夹，避免日常截图与生活照混入。请前往「文件夹目录」将摄影文件夹设为摄影目录，或直接导入新目录。
        </div>
        <div class="mt-4 flex flex-wrap items-center justify-center gap-2">
          <button
            type="button"
            class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90"
            @click="library.setActiveView('folders')"
          >
            前往文件夹目录
          </button>
          <button
            type="button"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-4 py-1.5 text-[12.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
            @click="settingsStore.openScanSourceModal()"
          >
            导入本地目录
          </button>
        </div>
      </template>
      <template v-else>
        <div class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
          当前筛选条件下没有照片
        </div>
        <div class="mt-1.5 text-[13px] text-[var(--ink-muted)]">
          可以切换筛选条件、选择其他文件夹，或点击上方“AI 自动评星与筛废片”开始分析。
        </div>
        <button
          v-if="filterMode !== 'all' || themeFilter !== 'all' || onlyRaw"
          type="button"
          class="mt-4 cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-4 py-1.5 text-[12.5px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
          @click="resetFilters"
        >
          重置筛选
        </button>
      </template>
    </div>

    <!-- 大图看片模式 (Loupe) — 单屏自适应锁高，无整页滚动 -->
    <div
      v-else-if="viewMode === 'loupe' && currentAsset"
      class="grid min-h-0 flex-1 grid-cols-1 gap-3 md:grid-cols-[minmax(0,1fr)_268px] xl:grid-cols-[minmax(0,1fr)_296px]"
    >
      <!-- 左侧看图舞台 + 底部胶片条 -->
      <div class="flex min-h-0 flex-col gap-2 rounded-[20px] border border-[var(--card-border)] bg-[#191815] p-2.5 text-[#F4EFE4]">
        <!-- 舞台顶栏 -->
        <div class="flex shrink-0 items-center justify-between text-[12px] text-[#CFC7B7]">
          <div class="flex min-w-0 items-center gap-2">
            <span class="truncate font-bold text-white">{{ currentAsset.filename }}</span>
            <span v-if="currentAsset.isRaw" class="shrink-0 rounded bg-[#342E21] px-1.5 py-0.5 text-[10.5px] font-bold text-[#EBD499]">
              {{ currentAsset.formatExt.toUpperCase() }} RAW
            </span>
            <span class="shrink-0 rounded bg-white/10 px-2 py-0.5 text-[11px]">
              {{ themeLabels[currentAsset.photoTheme] }}
            </span>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <span>{{ activeIndex + 1 }} / {{ items.length }}</span>
            <button
              type="button"
              class="cursor-pointer rounded-full bg-white/10 px-2.5 py-0.5 text-[11px] hover:bg-white/20"
              @click="zoomed = !zoomed; if (zoomed) { zoomOriginX = 50; zoomOriginY = 50; }"
            >
              {{ zoomed ? "适应窗口 (Space)" : "2.2× 跟随检焦 (Space)" }}
            </button>
          </div>
        </div>

        <!-- 主图区域（光标跟随局部 2.2× 放大检焦） -->
        <div
          class="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-[14px] bg-[#11100E]"
          :class="zoomed ? 'cursor-zoom-out' : 'cursor-zoom-in'"
          @click="handleStageClick"
          @mousemove="handleStageMouseMove"
        >
          <img
            :src="currentAsset.hdThumbUrl"
            :alt="currentAsset.filename"
            class="h-full w-full select-none object-contain transition-transform duration-150 ease-out"
            :style="
              zoomed
                ? { transform: 'scale(2.2)', transformOrigin: `${zoomOriginX}% ${zoomOriginY}%` }
                : { transform: 'scale(1)', transformOrigin: '50% 50%' }
            "
          />

          <!-- 左右切换按钮 -->
          <button
            type="button"
            class="absolute left-3 top-1/2 -translate-y-1/2 cursor-pointer rounded-full bg-black/50 px-3 py-2 text-[16px] text-white hover:bg-black/75"
            @click.stop="stepPhoto(-1)"
          >
            ‹
          </button>
          <button
            type="button"
            class="absolute right-3 top-1/2 -translate-y-1/2 cursor-pointer rounded-full bg-black/50 px-3 py-2 text-[16px] text-white hover:bg-black/75"
            @click.stop="stepPhoto(1)"
          >
            ›
          </button>

          <!-- 浮层状态角标 -->
          <div class="pointer-events-none absolute left-3 top-3 flex items-center gap-1.5">
            <span
              v-if="currentAsset.pickFlag < 0"
              class="rounded-full bg-[#B94632] px-2.5 py-0.5 text-[11.5px] font-bold text-white"
            >
              废片 (X)
            </span>
            <span
              v-else-if="currentAsset.pickFlag > 0"
              class="rounded-full bg-[#2E7D4F] px-2.5 py-0.5 text-[11.5px] font-bold text-white"
            >
              留用 (P)
            </span>
            <span
              v-if="currentAsset.effectiveRating > 0"
              class="rounded-full bg-black/65 px-2.5 py-0.5 text-[12px] font-bold text-[#F4CA64]"
            >
              {{ "★".repeat(currentAsset.effectiveRating) }}
            </span>
          </div>
        </div>

        <!-- 底部稳定胶片条（固定列表 + 当前帧自动居中滚动，切图不跳动） -->
        <div
          ref="filmstripRef"
          class="flex shrink-0 items-center gap-1.5 overflow-x-auto pb-0.5 pt-0.5"
        >
          <button
            v-for="(item, idx) in items"
            :key="item.id"
            :data-active="item.id === currentAsset.id ? 'true' : 'false'"
            type="button"
            class="relative h-12 w-12 shrink-0 cursor-pointer overflow-hidden rounded-[8px] border-2 transition"
            :class="
              item.id === currentAsset.id
                ? 'border-[#EBD499] opacity-100'
                : 'border-transparent opacity-65 hover:opacity-100'
            "
            @click="activeIndex = idx; zoomed = false"
          >
            <img :src="item.thumbUrl" alt="" class="h-full w-full object-cover" loading="lazy" />
            <span
              v-if="item.pickFlag < 0"
              class="absolute inset-x-0 bottom-0 bg-[#B94632]/90 text-center text-[9px] font-bold text-white"
            >
              废片
            </span>
            <span
              v-else-if="item.effectiveRating > 0"
              class="absolute inset-x-0 bottom-0 bg-black/70 text-center text-[9px] font-bold text-[#F4CA64]"
            >
              {{ item.effectiveRating }}★
            </span>
          </button>
        </div>

        <div class="flex shrink-0 flex-wrap items-center justify-between text-[11px] text-[#9E9688]">
          <span>快捷键：← / → 切图 · 1~5 评星 · 0 清除 · P 留用 · X 废片 · 点击/Space 放大检焦</span>
          <span v-if="currentAsset.xmpSyncedAt" class="text-[#8FC6A0]">已同步 .xmp</span>
        </div>
      </div>

      <!-- 右侧参数与 AI 诊断面板（独立纵向滚动，不撑破单屏） -->
      <div class="flex min-h-0 flex-col gap-3 overflow-y-auto rounded-[20px] border border-[var(--card-border)] bg-[var(--card-light)] p-3.5">
        <div>
          <div class="flex items-center justify-between">
            <span class="text-[12px] font-bold text-[var(--ink-muted)]">星级与标记</span>
            <button
              v-if="currentAsset.effectiveRating > 0"
              type="button"
              class="cursor-pointer text-[11px] font-semibold text-[var(--ink-muted)] hover:text-[var(--ink-primary)]"
              title="清除星级（快捷键 0，或再次点击当前星级）"
              @click="applyRating(currentAsset, 0)"
            >
              清除星级 (0)
            </button>
          </div>
          <div class="mt-2 flex items-center gap-1.5">
            <button
              v-for="star in [1, 2, 3, 4, 5]"
              :key="star"
              type="button"
              class="flex-1 cursor-pointer rounded-[10px] border py-1.5 text-[12.5px] font-extrabold transition"
              :class="
                currentAsset.effectiveRating >= star
                  ? 'border-[#D9B15F] bg-[#FDF4DC] text-[#A87616]'
                  : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-muted)] hover:bg-[#EFE8D8]'
              "
              :title="currentAsset.effectiveRating === star ? '再次点击取消星级' : `评为 ${star} 星`"
              @click="applyRating(currentAsset, currentAsset.effectiveRating === star ? 0 : star)"
            >
              {{ star }}★
            </button>
          </div>
          <div class="mt-2 grid grid-cols-3 gap-1.5">
            <button
              type="button"
              class="cursor-pointer rounded-[10px] border py-1.5 text-[12px] font-bold transition"
              :class="
                currentAsset.pickFlag > 0
                  ? 'border-[#2E7D4F] bg-[#E8F5EE] text-[#21613C]'
                  : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-primary)]'
              "
              @click="applyPickFlag(currentAsset, 1)"
            >
              留用 (P)
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-[10px] border py-1.5 text-[12px] font-bold transition"
              :class="
                currentAsset.pickFlag < 0
                  ? 'border-[#C2533F] bg-[#FCECE8] text-[var(--accent-red)]'
                  : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-primary)]'
              "
              @click="applyPickFlag(currentAsset, -1)"
            >
              废片 (X)
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-[10px] border border-[var(--card-border)] bg-[#FAF6EC] py-1.5 text-[12px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
              @click="applyPickFlag(currentAsset, 0)"
            >
              未标 (U)
            </button>
          </div>
        </div>

        <!-- 题材与 AI 依据 -->
        <div class="border-t border-[var(--divider-light)] pt-3">
          <div class="flex items-center justify-between">
            <span class="text-[12px] font-bold text-[var(--ink-muted)]">拍摄题材</span>
            <KuroSelect
              :model-value="currentAsset.photoTheme"
              :options="assetThemeOptions"
              variant="compact"
              align="right"
              :menu-min-width="136"
              @update:model-value="(val) => currentAsset && applyTheme(currentAsset, val as PhotoThemeKey)"
            />
          </div>

          <div v-if="currentAsset.reasons.length > 0" class="mt-2.5 flex flex-wrap gap-1.5">
            <span
              v-for="reason in currentAsset.reasons"
              :key="reason"
              class="rounded-full bg-[#EFE8D8] px-2.5 py-0.5 text-[11.5px] font-semibold text-[var(--ink-primary)]"
            >
              {{ reason }}
            </span>
          </div>
        </div>

        <!-- 光学质量指标 -->
        <div class="flex flex-col gap-2 border-t border-[var(--divider-light)] pt-3 text-[12px]">
          <div class="flex items-center justify-between">
            <span class="font-bold text-[var(--ink-muted)]">光学与焦点诊断</span>
            <span v-if="currentAsset.subjectSharpness === null" class="text-[11px] text-[var(--ink-muted)]">
              未分析
            </span>
          </div>
          <div
            v-if="currentAsset.subjectSharpness === null"
            class="rounded-[10px] border border-dashed border-[#D3C8B2] bg-[#FAF6EC] px-2.5 py-2 text-[11.5px] leading-relaxed text-[var(--ink-secondary)]"
          >
            当前目录尚未运行选片分析。建议先点击上方「切换文件夹」选中要处理的目录，再点「AI 自动评星与筛废片」生成星级与焦点指标。
          </div>

          <div>
            <div class="flex justify-between">
              <span class="text-[var(--ink-secondary)]">主体 / 焦点锐度</span>
              <strong class="serif-num">{{ currentAsset.subjectSharpness?.toFixed(1) ?? "—" }}</strong>
            </div>
            <div class="mt-1 h-1.5 overflow-hidden rounded-full bg-[#E9E1D0]">
              <div
                class="h-full bg-[var(--card-dark)]"
                :style="{ width: `${Math.min(100, currentAsset.subjectSharpness ?? 0)}%` }"
              ></div>
            </div>
          </div>

          <div class="flex justify-between">
            <span class="text-[var(--ink-secondary)]">全图平均锐度</span>
            <strong class="serif-num">{{ currentAsset.globalSharpness?.toFixed(1) ?? "—" }}</strong>
          </div>
          <div class="flex justify-between">
            <span class="text-[var(--ink-secondary)]">高光过曝占比</span>
            <strong class="serif-num" :class="(currentAsset.highlightClipPct ?? 0) >= 15 ? 'text-[var(--accent-red)]' : ''">
              {{ currentAsset.highlightClipPct !== null ? `${currentAsset.highlightClipPct.toFixed(1)}%` : "—" }}
            </strong>
          </div>
          <div class="flex justify-between">
            <span class="text-[var(--ink-secondary)]">暗部死黑占比</span>
            <strong class="serif-num">
              {{ currentAsset.shadowClipPct !== null ? `${currentAsset.shadowClipPct.toFixed(1)}%` : "—" }}
            </strong>
          </div>
          <div v-if="currentAsset.hasFace" class="flex justify-between">
            <span class="text-[var(--ink-secondary)]">人像检测</span>
            <strong :class="currentAsset.hasClosedEye ? 'text-[var(--accent-red)]' : 'text-[#21613C]'">
              {{ currentAsset.hasClosedEye ? "疑似闭眼" : currentAsset.hasSmile ? "自然微笑" : "检测到人脸" }}
            </strong>
          </div>
        </div>

        <!-- 文件信息 -->
        <div class="mt-auto flex flex-col gap-1.5 border-t border-[var(--divider-light)] pt-3 text-[11.5px] text-[var(--ink-muted)]">
          <div class="flex justify-between">
            <span>分辨率 / 体积</span>
            <span>{{ currentAsset.width }}×{{ currentAsset.height }} · {{ formatBytes(currentAsset.fileSize) }}</span>
          </div>
          <div v-if="currentAsset.relDir" class="truncate" :title="currentAsset.relDir">
            子目录：{{ currentAsset.relDir }}
          </div>
          <button
            type="button"
            class="mt-1.5 w-full cursor-pointer rounded-[10px] border border-[var(--card-border)] bg-[#FAF6EC] py-1.5 text-[12px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
            @click="handleRevealCurrent"
          >
            在{{ settingsStore.fileManagerName }}中定位
          </button>
        </div>
      </div>
    </div>

    <!-- 网格总览模式 (Grid) — 内部独立滚动 -->
    <div
      v-else
      class="min-h-0 flex-1 overflow-y-auto pr-1"
    >
      <div class="grid grid-cols-2 gap-3 pb-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
        <div
          v-for="(item, idx) in items"
          :key="item.id"
          class="group relative flex cursor-pointer flex-col overflow-hidden rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] transition hover:border-[#C5B494] hover:shadow-sm"
          @click="activeIndex = idx; viewMode = 'loupe'"
        >
          <div class="relative aspect-[4/3] w-full overflow-hidden bg-[#1D1C18]">
            <img :src="item.thumbUrl" :alt="item.filename" class="h-full w-full object-cover" loading="lazy" />
            <div class="absolute left-2 top-2 flex items-center gap-1">
              <span v-if="item.isRaw" class="rounded bg-[#24221D]/90 px-1.5 py-0.5 text-[10px] font-bold text-[#EBD499]">
                RAW
              </span>
              <span v-if="item.pickFlag < 0" class="rounded bg-[#B94632] px-1.5 py-0.5 text-[10px] font-bold text-white">
                废片
              </span>
            </div>
            <span
              v-if="item.effectiveRating > 0"
              class="absolute bottom-2 right-2 rounded-full bg-black/70 px-2 py-0.5 text-[10.5px] font-bold text-[#F4CA64]"
            >
              {{ "★".repeat(item.effectiveRating) }}
            </span>
          </div>
          <div class="flex items-center justify-between gap-2 px-2.5 py-2 text-[11.5px]">
            <span class="truncate font-bold text-[var(--ink-primary)]">{{ item.filename }}</span>
            <span class="shrink-0 text-[var(--ink-muted)]">{{ themeLabels[item.photoTheme] }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- 废片安全清理确认弹窗 -->
    <Teleport to="body">
      <div
        v-if="cleanupConfirmOpen"
        class="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(24,22,18,0.5)] p-4 backdrop-blur-[2px]"
        role="dialog"
        aria-modal="true"
        @click.self="cleanupConfirmOpen = false"
      >
        <div class="w-full max-w-[440px] rounded-[22px] border border-[var(--card-border)] bg-[var(--bg-paper)] p-5 shadow-2xl">
          <div class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">
            清理当前目录废片
          </div>
          <div class="mt-2 text-[13px] leading-relaxed text-[var(--ink-secondary)]">
            将当前范围内标记为「废片」的 <strong>{{ summary.rejectsCount }}</strong> 张本地照片（约
            <strong>{{ formatBytes(summary.rejectBytes) }}</strong>）安全移入系统{{ settingsStore.trashName }}，不会永久销毁，随时可还原。
          </div>

          <label class="mt-3.5 flex cursor-pointer items-start gap-2.5 rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] p-3 text-[12.5px]">
            <input v-model="includeRawJpgPairs" type="checkbox" class="mt-0.5 accent-[#24221D]" />
            <div>
              <div class="font-bold text-[var(--ink-primary)]">联动清理同目录同名 RAW + JPG 配对</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                开启后，若某张 JPG 或 RAW 标为废片，同目录同名另一格式文件也会一并移入{{ settingsStore.trashName }}。
              </div>
            </div>
          </label>

          <div class="mt-5 flex justify-end gap-2">
            <button
              type="button"
              class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-4 py-1.5 text-[12.5px] font-semibold text-[var(--ink-primary)]"
              @click="cleanupConfirmOpen = false"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="cleaningRejects"
              class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-1.5 text-[12.5px] font-bold text-white hover:opacity-90 disabled:opacity-50"
              @click="handleConfirmCleanupRejects"
            >
              {{ cleaningRejects ? "正在移入…" : `确认移入${settingsStore.trashName}` }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>
