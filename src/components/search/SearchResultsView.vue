<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invokeCleanupAssets, invokeMarkAssetsReviewed, invokeSetAssetLocked } from "@/api/commands";
import { isTauriRuntime } from "@/api/tauri";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSearchStore } from "@/stores/search";
import { useSettingsStore } from "@/stores/settings";
import type { SearchHitDto, SearchMode } from "@/types/media";
import { formatBytes, formatDateTime } from "@/utils/format";

const search = useSearchStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();
const lightbox = useLightboxStore();
const settingsStore = useSettingsStore();

const selectedIds = ref<Set<number>>(new Set());
const batchBusy = ref(false);
const confirmCleanup = ref(false);

watch(
  () => search.response?.query,
  () => {
    selectedIds.value = new Set();
    confirmCleanup.value = false;
  }
);

watch(
  () => selectedIds.value.size,
  (size) => {
    if (size === 0) confirmCleanup.value = false;
  }
);

const hits = computed(() => search.response?.hits ?? []);
const selectedCount = computed(() => selectedIds.value.size);
const selectedBytes = computed(() =>
  hits.value
    .filter((h) => selectedIds.value.has(h.asset.id))
    .reduce((acc, h) => acc + h.asset.fileSize, 0)
);

const modes: Array<{ key: SearchMode; label: string }> = [
  { key: "hybrid", label: "智能混合" },
  { key: "ocr", label: "仅搜文字" },
  { key: "semantic", label: "仅搜画面" }
];

const mediaFilters: Array<{ key: "all" | "image" | "video" | "screenshot"; label: string }> = [
  { key: "all", label: "全部" },
  { key: "screenshot", label: "仅截图" },
  { key: "image", label: "照片" },
  { key: "video", label: "视频" }
];

function switchMode(m: SearchMode) {
  if (search.mode === m) return;
  search.mode = m;
  void search.executeSearch();
}

function switchMediaType(mt: "all" | "image" | "video" | "screenshot") {
  if (search.mediaType === mt) return;
  search.mediaType = mt;
  void search.executeSearch();
}

function toggleSelect(assetId: number) {
  const next = new Set(selectedIds.value);
  if (next.has(assetId)) next.delete(assetId);
  else next.add(assetId);
  selectedIds.value = next;
}

function selectAll() {
  if (selectedIds.value.size === hits.value.length) {
    selectedIds.value = new Set();
  } else {
    selectedIds.value = new Set(hits.value.map((h) => h.asset.id));
  }
}

function matchBadgeLabel(hit: SearchHitDto): { text: string; cls: string } {
  switch (hit.matchSource) {
    case "hybrid":
      return { text: "文字+画面", cls: "bg-[#3C2F1E] text-[#F2D27C]" };
    case "ocr":
      return { text: "图内文字", cls: "bg-[#2C465E] text-[#CBE3F7]" };
    case "semantic":
      return { text: "画面语义", cls: "bg-[#34543F] text-[#CBE8D3]" };
    case "tag":
      return { text: "内容标签", cls: "bg-[#4A3B28] text-[#F0DEC0]" };
    case "filter":
      return { text: "条件筛选", cls: "bg-[#3F3A2F] text-[#E8DFC8]" };
    default:
      return { text: "文件名", cls: "bg-[#3A352C] text-[#DDD5C4]" };
  }
}

function openHitInLightbox(index: number) {
  const entries = hits.value.map((hit) => ({
    asset: hit.asset,
    badgeText: matchBadgeLabel(hit).text,
    reasonTags: hit.ocrSnippet ? [`文字：${hit.ocrSnippet.slice(0, 28)}`] : []
  }));
  lightbox.open({
    entries,
    startIndex: index,
    title: `搜索「${search.response?.query ?? search.query}」`,
    isSelected: (id: number) => selectedIds.value.has(id),
    onToggleSelect: (id: number) => toggleSelect(id)
  });
}

async function handleBatchCleanup() {
  if (!selectedIds.value.size || batchBusy.value) return;
  if (!confirmCleanup.value) {
    confirmCleanup.value = true;
    return;
  }
  const ids = Array.from(selectedIds.value);
  const selectedSet = new Set(ids);
  const hasPhotoKit = hits.value.some(
    (h) => selectedSet.has(h.asset.id) && h.asset.sourceType === "photokit"
  );
  const hasLocal = hits.value.some(
    (h) => selectedSet.has(h.asset.id) && h.asset.sourceType !== "photokit"
  );
  batchBusy.value = true;
  try {
    if (isTauriRuntime()) {
      const res = await invokeCleanupAssets(ids, "search");
      if (!res.cancelled) {
        const failed = new Set(res.failedIds);
        const removed = ids.filter((id) => !failed.has(id));
        if (removed.length > 0) {
          search.removeHitsByAssetIds(removed);
        }
        // 仅保留失败项的选中状态，绝不全失败时清空选区并误报成功
        selectedIds.value = new Set(res.failedIds);
        confirmCleanup.value = false;
        if (res.deletedCount === 0) {
          library.showToast(`移入${settingsStore.trashName}失败（${res.failedIds.length} 项），已保留选中状态`);
        } else {
          await Promise.all([
            library.refreshFromBackend(true),
            search.refreshStatuses(),
            cleanup.refreshSwipeDeck()
          ]);
          const trashName = settingsStore.trashName;
          const targetLabel =
            hasPhotoKit && hasLocal
              ? `${trashName} / 最近删除`
              : hasPhotoKit
                ? "「最近删除」"
                : trashName;
          const suffix = failed.size > 0 ? `，失败 ${failed.size} 项已保留` : "";
          library.showToast(`已移入${targetLabel} ${res.deletedCount} 项${suffix}`);
        }
      }
    } else {
      search.removeHitsByAssetIds(ids);
      selectedIds.value = new Set();
      confirmCleanup.value = false;
      library.showToast(`演示模式：已移除 ${ids.length} 项`);
    }
  } catch (e) {
    library.showToast(e instanceof Error ? e.message : String(e));
  } finally {
    batchBusy.value = false;
  }
}

async function handleBatchKeep() {
  if (!selectedIds.value.size || batchBusy.value) return;
  const ids = Array.from(selectedIds.value);
  batchBusy.value = true;
  try {
    await invokeMarkAssetsReviewed(ids, true);
    selectedIds.value = new Set();
    library.showToast(`已将 ${ids.length} 项标记为保留`);
  } catch (e) {
    library.showToast(e instanceof Error ? e.message : String(e));
  } finally {
    batchBusy.value = false;
  }
}

async function handleBatchLock() {
  if (!selectedIds.value.size || batchBusy.value) return;
  const ids = Array.from(selectedIds.value);
  batchBusy.value = true;
  try {
    await Promise.all(ids.map((id) => invokeSetAssetLocked(id, true)));
    const lockSet = new Set(ids);
    if (search.response) {
      search.response = {
        ...search.response,
        hits: search.response.hits.map((h) =>
          lockSet.has(h.asset.id)
            ? { ...h, asset: { ...h.asset, isLocked: true } }
            : h
        )
      };
    }
    selectedIds.value = new Set();
    confirmCleanup.value = false;
    library.showToast(`已永久锁定 ${ids.length} 项照片`);
  } catch (e) {
    library.showToast(e instanceof Error ? e.message : String(e));
  } finally {
    batchBusy.value = false;
  }
}

function openSettingsForSearch() {
  settingsStore.openSettings("search", "search-settings");
}
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col gap-3">
    <!-- 顶部搜索结果工具栏 -->
    <div class="flex flex-wrap items-center justify-between gap-2.5 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3">
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-bold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8]"
          @click="search.closeSearch()"
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 18l-6-6 6-6" />
          </svg>
          <span>返回</span>
        </button>

        <span class="text-[13.5px] font-extrabold text-[var(--ink-primary)]">
          「{{ search.response?.query ?? search.query }}」
        </span>
        <span v-if="search.response && !search.loading" class="text-[12px] text-[var(--ink-muted)]">
          共 <strong class="serif-num text-[var(--ink-primary)]">{{ search.response.total }}</strong> 项 · {{ search.response.elapsedMs }} ms
        </span>

        <span
          v-for="chip in search.response?.parsedFilters ?? []"
          :key="chip"
          class="rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--accent-red)]"
        >
          {{ chip }}
        </span>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <!-- 检索模式切换 -->
        <div class="inline-flex rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5">
          <button
            v-for="m in modes"
            :key="m.key"
            type="button"
            class="cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition"
            :class="
              search.mode === m.key
                ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
            "
            @click="switchMode(m.key)"
          >
            {{ m.label }}
          </button>
        </div>

        <!-- 媒体类型过滤 -->
        <div class="inline-flex rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5">
          <button
            v-for="mf in mediaFilters"
            :key="mf.key"
            type="button"
            class="cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition"
            :class="
              search.mediaType === mf.key
                ? 'bg-[var(--accent-red)] text-[#FAF6EE]'
                : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
            "
            @click="switchMediaType(mf.key)"
          >
            {{ mf.label }}
          </button>
        </div>
      </div>
    </div>

    <!-- 索引覆盖与自然语言模型引导条 -->
    <div
      v-if="search.response && (!search.response.semanticAvailable || search.response.ocrIndexedCount < search.response.ocrTotalImages)"
      class="flex flex-wrap items-center justify-between gap-2 rounded-[14px] border border-[var(--divider-light)] bg-[#F7F1E3] px-3.5 py-2 text-[12px] text-[var(--ink-secondary)]"
    >
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span v-if="search.response.ocrTotalImages > 0">
          图内文字索引：已建立 <strong class="serif-num text-[var(--ink-primary)]">{{ search.response.ocrIndexedCount.toLocaleString() }}</strong> / {{ search.response.ocrTotalImages.toLocaleString() }} 张
        </span>
        <span v-if="!search.response.semanticAvailable">
          · 尚未安装中英自然语言搜图包（当前仅通过 OCR 文字、文件名与标签匹配）
        </span>
      </div>
      <button
        type="button"
        class="shrink-0 cursor-pointer rounded-full border border-[var(--card-border)] bg-[var(--card-light)] px-3 py-1 text-[11.5px] font-bold text-[var(--accent-red)] transition hover:bg-[#FAF0EC]"
        @click="openSettingsForSearch"
      >
        前往偏好设置补全
      </button>
    </div>

    <!-- 批量操作栏 -->
    <div
      v-if="hits.length > 0"
      class="flex flex-wrap items-center justify-between gap-2 rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-2 text-[12px]"
    >
      <div class="flex items-center gap-2.5">
        <button
          type="button"
          class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
          @click="selectAll"
        >
          {{ selectedCount === hits.length ? "取消全选" : "全选结果" }}
        </button>
        <span class="text-[var(--ink-muted)]">
          已选 <strong class="serif-num text-[var(--ink-primary)]">{{ selectedCount }}</strong> 项
          <template v-if="selectedCount > 0">（{{ formatBytes(selectedBytes) }}）</template>
        </span>
      </div>

      <div v-if="selectedCount > 0" class="flex items-center gap-2">
        <button
          type="button"
          :disabled="batchBusy"
          class="cursor-pointer rounded-[9px] border border-[#CFE0C0] bg-[#EEF3E8] px-3 py-1 text-[11.5px] font-bold text-[#476633] hover:opacity-90 disabled:opacity-50"
          @click="handleBatchKeep"
        >
          标为保留
        </button>
        <button
          type="button"
          :disabled="batchBusy"
          class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-50"
          @click="handleBatchLock"
        >
          永久锁定
        </button>
        <template v-if="!confirmCleanup">
          <button
            type="button"
            :disabled="batchBusy"
            class="cursor-pointer rounded-[9px] bg-[var(--accent-red)] px-3 py-1 text-[11.5px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)] disabled:opacity-50"
            @click="handleBatchCleanup"
          >
            移入{{ settingsStore.trashName }} ({{ selectedCount }})
          </button>
        </template>
        <template v-else>
          <button
            type="button"
            :disabled="batchBusy"
            class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8] disabled:opacity-50"
            @click="confirmCleanup = false"
          >
            取消
          </button>
          <button
            type="button"
            :disabled="batchBusy"
            class="cursor-pointer rounded-[9px] bg-[var(--accent-red)] px-3 py-1 text-[11.5px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)] disabled:opacity-50"
            @click="handleBatchCleanup"
          >
            确认移入 ({{ selectedCount }})
          </button>
        </template>
      </div>
    </div>

    <!-- 加载中 / 错误 / 空态 -->
    <div
      v-if="search.loading"
      class="flex flex-1 items-center justify-center rounded-[20px] border border-[var(--card-border)] bg-[var(--card-light)] py-16 text-[13.5px] font-semibold text-[var(--ink-muted)]"
    >
      正在本地检索图内文字与画面语义…
    </div>

    <div
      v-else-if="search.error"
      class="flex flex-1 flex-col items-center justify-center gap-2 rounded-[20px] border border-[#E5C8BE] bg-[#FAF0EC] py-14 text-center"
    >
      <div class="text-[14px] font-bold text-[var(--accent-red)]">搜索出错</div>
      <div class="text-[12.5px] text-[var(--ink-secondary)]">{{ search.error }}</div>
    </div>

    <div
      v-else-if="hits.length === 0"
      class="flex flex-1 flex-col items-center justify-center gap-2.5 rounded-[20px] border border-[var(--card-border)] bg-[var(--card-light)] py-16 text-center"
    >
      <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">没有找到匹配的照片</div>
      <p class="max-w-[420px] text-[12.5px] text-[var(--ink-muted)]">
        可以尝试更短的关键词，或在「偏好设置」中补建全库图内文字索引 / 安装自然语言搜图包。
      </p>
      <button
        type="button"
        class="mt-1 cursor-pointer rounded-[10px] bg-[var(--card-dark)] px-4 py-1.5 text-[12px] font-bold text-[var(--ink-on-dark)] hover:opacity-90"
        @click="openSettingsForSearch"
      >
        打开偏好设置
      </button>
    </div>

    <!-- 搜索结果卡片网格 -->
    <div
      v-else
      class="grid grid-cols-2 gap-3 pb-6 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5"
    >
      <article
        v-for="(hit, idx) in hits"
        :key="hit.asset.id"
        class="group relative flex flex-col overflow-hidden rounded-[16px] border bg-[var(--card-light)] transition"
        :class="
          selectedIds.has(hit.asset.id)
            ? 'border-[var(--accent-red)] ring-2 ring-[rgba(169,81,64,0.22)]'
            : 'border-[var(--card-border)] hover:-translate-y-[1px] hover:shadow-[0_8px_20px_rgba(32,26,18,0.1)]'
        "
      >
        <div
          class="relative aspect-[4/3] w-full cursor-pointer overflow-hidden bg-[#23211C]"
          @click="openHitInLightbox(idx)"
        >
          <ThumbImage
            :src="hit.asset.thumbUrl"
            :alt="hit.asset.filename"
            img-class="object-cover transition duration-200 group-hover:scale-[1.03]"
          />

          <!-- 左上选择框 -->
          <button
            type="button"
            class="absolute top-2 left-2 flex h-6 w-6 cursor-pointer items-center justify-center rounded-full border transition"
            :class="
              selectedIds.has(hit.asset.id)
                ? 'border-[var(--accent-red)] bg-[var(--accent-red)] text-white'
                : 'border-white/55 bg-black/35 text-transparent hover:border-white'
            "
            :aria-label="selectedIds.has(hit.asset.id) ? '取消选中' : '选中'"
            @click.stop="toggleSelect(hit.asset.id)"
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
              <path d="M20 6L9 17l-5-5" />
            </svg>
          </button>

          <!-- 右上命中来源徽章 -->
          <span
            class="absolute top-2 right-2 rounded-full px-2 py-0.5 text-[10.5px] font-bold shadow-sm"
            :class="matchBadgeLabel(hit).cls"
          >
            {{ matchBadgeLabel(hit).text }}
          </span>
        </div>

        <div class="flex flex-1 flex-col gap-1 px-3 py-2.5">
          <div class="truncate text-[12px] font-bold text-[var(--ink-primary)]" :title="hit.asset.filename">
            {{ hit.asset.filename }}
          </div>
          <div class="flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
            <span>{{ formatDateTime(hit.asset.takenAt) }}</span>
            <span class="serif-num">{{ formatBytes(hit.asset.fileSize) }}</span>
          </div>
          <p
            v-if="hit.ocrSnippet"
            class="mt-0.5 line-clamp-2 rounded-[8px] bg-[#F5EFE2] px-2 py-1 text-[11px] leading-[1.35] text-[var(--ink-secondary)]"
            :title="hit.ocrSnippet"
          >
            {{ hit.ocrSnippet }}
          </p>
        </div>
      </article>
    </div>
  </section>
</template>
