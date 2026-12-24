<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  fetchCullingAssets,
  invokeCleanupCullingRejects,
  invokeExportCullingXmp,
  invokeRunFolderCulling,
  invokeUpdateAssetCulling
} from "@/api/commands";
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
const activeIndex = ref(0);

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
  const nextFlag = rating >= 4 ? 1 : asset.pickFlag < 0 && rating > 0 ? 0 : asset.pickFlag;
  try {
    await invokeUpdateAssetCulling([asset.id], {
      userRating: rating,
      pickFlag: nextFlag
    });
    asset.userRating = rating;
    asset.effectiveRating = rating;
    asset.pickFlag = nextFlag;
    void loadAssets(asset.id);
  } catch (err) {
    library.showToast(`更新星级失败：${String(err)}`);
  }
}

async function applyPickFlag(asset: CullingAssetDto, flag: -1 | 0 | 1) {
  const nextRating = flag < 0 ? 1 : asset.effectiveRating;
  try {
    await invokeUpdateAssetCulling([asset.id], {
      pickFlag: flag,
      userRating: flag < 0 ? 1 : undefined
    });
    asset.pickFlag = flag;
    if (flag < 0) {
      asset.userRating = 1;
      asset.effectiveRating = 1;
    } else {
      asset.effectiveRating = nextRating;
    }
    void loadAssets(asset.id);
  } catch (err) {
    library.showToast(`更新留用/废片标记失败：${String(err)}`);
  }
}

async function applyTheme(asset: CullingAssetDto, theme: PhotoThemeKey) {
  try {
    await invokeUpdateAssetCulling([asset.id], { photoTheme: theme });
    asset.photoTheme = theme;
    void loadAssets(asset.id);
  } catch (err) {
    library.showToast(`更新题材失败：${String(err)}`);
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

function resetScopeToAll() {
  library.openFolderForCulling({
    sourceRoot: null,
    relDir: null,
    displayName: "全部图库"
  });
}

function stepPhoto(delta: number) {
  if (items.value.length === 0) return;
  const next = activeIndex.value + delta;
  if (next >= 0 && next < items.value.length) {
    activeIndex.value = next;
    zoomed.value = false;
  }
}

function isModalBlockingShortcuts(): boolean {
  return (
    settingsStore.settingsModalOpen ||
    settingsStore.scanSourceModalOpen ||
    cleanup.modalOpen ||
    lightbox.isOpen ||
    cleanupConfirmOpen.value
  );
}

function handleKeyDown(e: KeyboardEvent) {
  if (library.activeView !== "culling") return;
  if (isModalBlockingShortcuts()) {
    if (e.key === "Escape" && cleanupConfirmOpen.value) {
      e.preventDefault();
      cleanupConfirmOpen.value = false;
    }
    return;
  }
  const tag = (e.target as HTMLElement | null)?.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
  if (e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;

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

watch(
  [
    () => library.cullingScope.sourceRoot,
    () => library.cullingScope.relDir,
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
  <div class="flex min-h-0 flex-1 flex-col gap-3 pb-4">
    <!-- 顶部目录范围与核心操作栏 -->
    <div class="flex flex-wrap items-center justify-between gap-2.5 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3">
      <div class="flex flex-wrap items-center gap-2">
        <span class="rounded-full bg-[#FAF6EC] border border-[var(--card-border)] px-3 py-1 text-[12.5px] font-bold text-[var(--ink-primary)]">
          目录：{{ library.cullingScope.displayName }}
        </span>
        <button
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
          @click="library.setActiveView('folders')"
        >
          切换文件夹
        </button>
        <button
          v-if="library.cullingScope.sourceRoot"
          type="button"
          class="cursor-pointer rounded-full border border-transparent px-2.5 py-1 text-[12px] font-semibold text-[var(--ink-muted)] hover:text-[var(--ink-primary)]"
          @click="resetScopeToAll"
        >
          查看全部
        </button>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <select
          v-model="themePreset"
          class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[12px] font-semibold text-[var(--ink-primary)] outline-none"
          title="自动选片时使用的题材评判预设"
        >
          <option value="auto">题材标准：自动识别</option>
          <option value="portrait">题材标准：人像（保护大光圈虚化）</option>
          <option value="landscape">题材标准：风光（看全局锐度与高光）</option>
          <option value="animal">题材标准：动物生态</option>
          <option value="night">题材标准：夜景（放宽暗部阈值）</option>
          <option value="food">题材标准：静物美食</option>
        </select>

        <button
          type="button"
          :disabled="runningCulling"
          class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90 disabled:opacity-50"
          @click="handleRunAutoCulling"
        >
          {{ runningCulling ? "正在分析评星…" : "AI 自动评星与筛废片" }}
        </button>

        <button
          type="button"
          :disabled="exportingXmp || summary.culledCount === 0"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-45"
          @click="handleExportXmp"
        >
          {{ exportingXmp ? "导出中…" : "导出 XMP" }}
        </button>

        <button
          type="button"
          :disabled="summary.rejectsCount === 0"
          class="cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3.5 py-1.5 text-[12px] font-bold text-[var(--accent-red)] hover:bg-[#F5E0D9] disabled:opacity-45"
          @click="cleanupConfirmOpen = true"
        >
          清理废片 ({{ summary.rejectsCount }})
        </button>
      </div>
    </div>

    <!-- 筛选与视图切换条 -->
    <div class="flex flex-wrap items-center justify-between gap-2 rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-2.5">
      <div class="flex flex-wrap items-center gap-1.5">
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
          class="cursor-pointer rounded-full px-3 py-1 text-[12px] font-bold transition"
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

      <div class="flex flex-wrap items-center gap-2">
        <label class="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-semibold text-[var(--ink-primary)]">
          <input v-model="onlyRaw" type="checkbox" class="accent-[#24221D]" />
          <span>仅 RAW ({{ summary.rawCount }})</span>
        </label>

        <select
          v-model="themeFilter"
          class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[12px] font-semibold text-[var(--ink-primary)] outline-none"
        >
          <option value="all">全部题材</option>
          <option value="portrait">人像 ({{ summary.portraitCount }})</option>
          <option value="landscape">风光 ({{ summary.landscapeCount }})</option>
          <option value="animal">动物 ({{ summary.animalCount }})</option>
          <option value="night">夜景 ({{ summary.nightCount }})</option>
          <option value="food">静物美食</option>
          <option value="general">通用</option>
        </select>

        <select
          v-model="sortBy"
          class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[12px] font-semibold text-[var(--ink-primary)] outline-none"
        >
          <option value="date_desc">拍摄时间 ↓</option>
          <option value="date_asc">拍摄时间 ↑</option>
          <option value="rating_desc">星级优先</option>
          <option value="sharpness_desc">主体锐度优先</option>
          <option value="filename_asc">文件名</option>
        </select>

        <div class="flex overflow-hidden rounded-full border border-[var(--card-border)] bg-[#FAF6EC] p-0.5 text-[11.5px] font-bold">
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

    <!-- 空状态 -->
    <div
      v-if="!loading && items.length === 0"
      class="flex flex-1 flex-col items-center justify-center rounded-[22px] border border-dashed border-[#D3C8B2] bg-[var(--card-light)] px-6 py-16 text-center"
    >
      <div class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
        当前筛选条件下没有照片
      </div>
      <div class="mt-1.5 text-[13px] text-[var(--ink-muted)]">
        可以切换筛选条件、选择其他文件夹，或点击上方“AI 自动评星与筛废片”开始分析。
      </div>
    </div>

    <!-- 大图看片模式 (Loupe) -->
    <div
      v-else-if="viewMode === 'loupe' && currentAsset"
      class="grid min-h-[520px] flex-1 grid-cols-1 gap-3.5 lg:grid-cols-[minmax(0,1fr)_310px]"
    >
      <!-- 左侧看图舞台 + 底部胶片条 -->
      <div class="flex min-h-0 flex-col gap-2.5 rounded-[22px] border border-[var(--card-border)] bg-[#191815] p-3 text-[#F4EFE4]">
        <!-- 舞台顶栏 -->
        <div class="flex items-center justify-between text-[12px] text-[#CFC7B7]">
          <div class="flex items-center gap-2 truncate">
            <span class="font-bold text-white">{{ currentAsset.filename }}</span>
            <span v-if="currentAsset.isRaw" class="rounded bg-[#342E21] px-1.5 py-0.5 text-[10.5px] font-bold text-[#EBD499]">
              {{ currentAsset.formatExt.toUpperCase() }} RAW
            </span>
            <span class="rounded bg-white/10 px-2 py-0.5 text-[11px]">
              {{ themeLabels[currentAsset.photoTheme] }}
            </span>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <span>{{ activeIndex + 1 }} / {{ items.length }}</span>
            <button
              type="button"
              class="cursor-pointer rounded-full bg-white/10 px-2.5 py-0.5 text-[11px] hover:bg-white/20"
              @click="zoomed = !zoomed"
            >
              {{ zoomed ? "适应窗口 (Space)" : "100% 检焦 (Space)" }}
            </button>
          </div>
        </div>

        <!-- 主图区域 -->
        <div
          class="relative flex min-h-[340px] flex-1 items-center justify-center overflow-auto rounded-[14px] bg-[#11100E]"
          @click="zoomed = !zoomed"
        >
          <img
            :src="currentAsset.hdThumbUrl"
            :alt="currentAsset.filename"
            class="select-none transition-transform duration-150"
            :class="zoomed ? 'max-w-none scale-150 cursor-zoom-out' : 'max-h-[460px] max-w-full cursor-zoom-in object-contain'"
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

        <!-- 底部快捷胶片条 -->
        <div class="flex items-center gap-2 overflow-x-auto pb-1 pt-1">
          <button
            v-for="(item, idx) in items.slice(Math.max(0, activeIndex - 12), Math.min(items.length, activeIndex + 24))"
            :key="item.id"
            type="button"
            class="relative h-14 w-14 shrink-0 cursor-pointer overflow-hidden rounded-[9px] border-2 transition"
            :class="
              item.id === currentAsset.id
                ? 'border-[#EBD499] scale-105'
                : 'border-transparent opacity-70 hover:opacity-100'
            "
            @click="activeIndex = Math.max(0, activeIndex - 12) + idx"
          >
            <img :src="item.thumbUrl" alt="" class="h-full w-full object-cover" loading="lazy" />
            <span
              v-if="item.pickFlag < 0"
              class="absolute inset-x-0 bottom-0 bg-[#B94632]/90 text-center text-[9.5px] font-bold text-white"
            >
              废片
            </span>
            <span
              v-else-if="item.effectiveRating > 0"
              class="absolute inset-x-0 bottom-0 bg-black/70 text-center text-[9.5px] font-bold text-[#F4CA64]"
            >
              {{ item.effectiveRating }}★
            </span>
          </button>
        </div>

        <div class="flex flex-wrap items-center justify-between text-[11px] text-[#9E9688]">
          <span>快捷键：← / → 切图 · 1~5 评星 · 0 清除 · P 留用 · X 废片 · Space 放大检焦</span>
          <span v-if="currentAsset.xmpSyncedAt" class="text-[#8FC6A0]">已同步 .xmp</span>
        </div>
      </div>

      <!-- 右侧参数与 AI 诊断面板 -->
      <div class="flex flex-col gap-3 rounded-[22px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div>
          <div class="text-[12px] font-bold text-[var(--ink-muted)]">星级与标记</div>
          <div class="mt-2 flex items-center gap-1.5">
            <button
              v-for="star in [1, 2, 3, 4, 5]"
              :key="star"
              type="button"
              class="flex-1 cursor-pointer rounded-[10px] border py-1.5 text-[13px] font-extrabold transition"
              :class="
                currentAsset.effectiveRating >= star
                  ? 'border-[#D9B15F] bg-[#FDF4DC] text-[#A87616]'
                  : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-muted)] hover:bg-[#EFE8D8]'
              "
              @click="applyRating(currentAsset, star)"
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
            <select
              :value="currentAsset.photoTheme"
              class="rounded-lg border border-[var(--card-border)] bg-[#FAF6EC] px-2 py-0.5 text-[12px] font-bold text-[var(--ink-primary)] outline-none"
              @change="applyTheme(currentAsset, ($event.target as HTMLSelectElement).value as PhotoThemeKey)"
            >
              <option value="portrait">人像</option>
              <option value="landscape">风光</option>
              <option value="animal">动物</option>
              <option value="night">夜景</option>
              <option value="food">静物美食</option>
              <option value="general">通用</option>
            </select>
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
          <div class="font-bold text-[var(--ink-muted)]">光学与焦点诊断</div>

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
            @click="library.revealAssetInFinder({
              ...currentAsset,
              mediaType: 'image',
              duration: 0,
              mediaSubtypes: currentAsset.isRaw ? 8 : 0,
              scanStage: 2,
              reviewed: false,
              aestheticScore: null,
              blurScore: null,
              isUtility: false,
              utilityCategory: null,
              utilityReason: null,
              ocrSummary: null,
              contentTags: []
            })"
          >
            在{{ settingsStore.fileManagerName }}中定位
          </button>
        </div>
      </div>
    </div>

    <!-- 网格总览模式 (Grid) -->
    <div
      v-else
      class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5"
    >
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
