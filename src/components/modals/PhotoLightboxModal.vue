<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { fetchAssetOcrText } from "@/api/commands";
import { isTauriRuntime } from "@/api/tauri";
import { useCleanupStore } from "@/stores/cleanup";
import ReviewGrid from "@/components/gallery/ReviewGrid.vue";
import StudioTools from "@/components/gallery/StudioTools.vue";
import AssetPreview from "@/components/gallery/AssetPreview.vue";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatResolution,
  toHdThumbUrl
} from "@/utils/format";

const library = useLibraryStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();

const cleanup = useCleanupStore();
const nativeWindow = isTauriRuntime();
const confirming = ref(false);
const grid = ref(false);
const filmstrip = ref<HTMLElement>();
const live = computed(() => cleanup.reviewActive && cleanup.currentCategory === "livephotos");
const selectedLabel = computed(() => live.value ? "已选" : "待删");
const total = computed(() => cleanup.reviewActive ? cleanup.modalTotal : lightbox.entries.length);

function inspect(index: number) {
  lightbox.jumpTo(index);
  grid.value = false;
}

watch([() => lightbox.currentIndex, filmstrip, () => lightbox.entries.length], () => {
  filmstrip.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest", inline: "center" });
}, { flush: "post" });

watch([() => lightbox.currentIndex, () => lightbox.entries.length], ([index, count]) => {
  if (cleanup.reviewActive && !cleanup.modalError && index >= count - 8 && cleanup.modalHasMore) {
    cleanup.loadModalPage();
  }
});

async function advance() {
  if (cleanup.reviewActive && !lightbox.hasNext && cleanup.modalHasMore) {
    const entry = lightbox.currentEntry;
    await cleanup.loadModalPage();
    if (entry !== lightbox.currentEntry || confirming.value || grid.value) return;
  }
  lightbox.next();
}
const decidedCount = computed(() => cleanup.keptIds.size + cleanup.selectedIds.size);

function decide(choice: "keep" | "trash" | "skip") {
  const entry = lightbox.currentEntry;
  if (!entry || cleanup.savingReview) return;
  cleanup.decide(entry.asset.id, choice);
  if (choice !== "skip") advance();
}

function closePreview() {
  if (cleanup.savingReview) return;
  if (confirming.value) confirming.value = false;
  else lightbox.close();
}

const zoomed = ref(false);
const original = ref("");
const painted = ref("");
const split = ref(100);
const working = ref(false);
const studioEntries = computed(() => lightbox.entries.map(e => e.asset));
const studioAsset = computed(() => {
  const a = lightbox.currentEntry?.asset;
  return nativeWindow && !grid.value && a && a.mediaType === "image" && a.sourceType !== "demo" && !/\.gif$/i.test(a.filename) ? a : null;
});
watch(studioAsset, () => {
  original.value = painted.value = "";
  working.value = false;
}, { flush: "sync" });
function display(base: string, result: string, percent: number) {
  original.value = base;
  painted.value = result;
  split.value = percent;
}
const pan = ref({ x: 0, y: 0 });
const dragging = ref(false);
const dragStart = ref({ x: 0, y: 0, originX: 0, originY: 0 });
const dragMoved = ref(false);

const filmstripItems = computed(() => {
  const list = lightbox.entries;
  if (list.length <= 1) return [];
  const windowHalf = 20;
  const start = list.length > 44 ? Math.max(0, lightbox.currentIndex - windowHalf) : 0;
  const end =
    list.length > 44
      ? Math.min(list.length, lightbox.currentIndex + windowHalf + 1)
      : list.length;
  return list.slice(start, end).map((entry, offset) => ({
    index: start + offset,
    entry
  }));
});

function resetZoom() {
  zoomed.value = false;
  pan.value = { x: 0, y: 0 };
  dragging.value = false;
  dragMoved.value = false;
}

function toggleZoom() {
  if (zoomed.value) {
    resetZoom();
  } else {
    zoomed.value = true;
    pan.value = { x: 0, y: 0 };
  }
}

function handlePointerDown(e: PointerEvent) {
  if (!zoomed.value || e.button !== 0) return;
  dragging.value = true;
  dragMoved.value = false;
  dragStart.value = {
    x: e.clientX,
    y: e.clientY,
    originX: pan.value.x,
    originY: pan.value.y
  };
  (e.currentTarget as HTMLElement)?.setPointerCapture?.(e.pointerId);
}

function handlePointerMove(e: PointerEvent) {
  if (!dragging.value || !zoomed.value) return;
  const dx = e.clientX - dragStart.value.x;
  const dy = e.clientY - dragStart.value.y;
  if (Math.abs(dx) > 4 || Math.abs(dy) > 4) {
    dragMoved.value = true;
  }
  pan.value = {
    x: dragStart.value.originX + dx,
    y: dragStart.value.originY + dy
  };
}

function handlePointerUp(e: PointerEvent) {
  if (!dragging.value) return;
  dragging.value = false;
  (e.currentTarget as HTMLElement)?.releasePointerCapture?.(e.pointerId);
}

function handleStageImageClick() {
  if (dragMoved.value) {
    dragMoved.value = false;
    return;
  }
  toggleZoom();
}

function preloadNeighbors(idx: number) {
  const candidates = [lightbox.entries[idx - 1], lightbox.entries[idx + 1]];
  for (const item of candidates) {
    if (!item) continue;
    const img = new Image();
    img.src = toHdThumbUrl(item.asset.thumbUrl);
  }
}

const ocrPanelOpen = ref(false);
const ocrLoading = ref(false);
const ocrText = ref<string | null>(null);
const ocrError = ref<string | null>(null);
let ocrSeq = 0;

async function toggleOcrPanel() {
  if (ocrPanelOpen.value) {
    ocrPanelOpen.value = false;
    ocrSeq += 1;
    ocrLoading.value = false;
    return;
  }
  const asset = lightbox.currentEntry?.asset;
  if (!asset || asset.mediaType !== "image") return;
  const targetId = asset.id;
  const seq = ++ocrSeq;
  ocrPanelOpen.value = true;
  ocrLoading.value = true;
  ocrError.value = null;
  try {
    const res = await fetchAssetOcrText(targetId, false);
    if (seq !== ocrSeq || !lightbox.isOpen || lightbox.currentEntry?.asset.id !== targetId) return;
    ocrText.value = res.text;
  } catch (e) {
    if (seq !== ocrSeq || !lightbox.isOpen || lightbox.currentEntry?.asset.id !== targetId) return;
    ocrError.value = e instanceof Error ? e.message : String(e);
    ocrText.value = asset.ocrSummary ?? null;
  } finally {
    if (seq === ocrSeq) {
      ocrLoading.value = false;
    }
  }
}

async function copyOcrText() {
  if (!ocrText.value) return;
  try {
    await navigator.clipboard.writeText(ocrText.value);
    library.showToast("已复制图内文字到剪贴板");
  } catch {
    library.showToast("复制失败，请手动选中复制");
  }
}

watch(
  [() => lightbox.isOpen, () => lightbox.currentIndex],
  ([open, idx]) => {
    resetZoom();
    confirming.value = false;
    ocrSeq += 1;
    ocrPanelOpen.value = false;
    ocrLoading.value = false;
    ocrText.value = null;
    ocrError.value = null;
    if (!open) grid.value = false;
    if (open) {
      preloadNeighbors(idx);
    }
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (!lightbox.isOpen || e.isComposing) return;
  if (working.value) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
    }
    return;
  }
  if (e.target instanceof Element && e.target.closest(".studio")) return;
  if (cleanup.savingReview || e.metaKey || e.ctrlKey || e.altKey) return;
  if (confirming.value) {
    if (e.key === "Escape") {
      e.preventDefault();
      confirming.value = false;
    }
    return;
  }
  if (grid.value) {
    if (e.key === "Escape") {
      e.preventDefault();
      grid.value = false;
    }
    return;
  }
  if (ocrPanelOpen.value && e.key === "Escape") {
    e.preventDefault();
    ocrSeq += 1;
    ocrPanelOpen.value = false;
    ocrLoading.value = false;
    return;
  }
  if (cleanup.reviewActive && ["k", "d"].includes(e.key.toLowerCase())) {
    e.preventDefault();
    if (!e.repeat) decide(e.key.toLowerCase() === "k" ? "keep" : "trash");
    return;
  }
  if (e.key === "ArrowLeft") {
    e.preventDefault();
    lightbox.prev();
  } else if (e.key === "ArrowRight") {
    e.preventDefault();
    advance();
  } else if (e.key === " ") {
    if (lightbox.canToggleSelect && !cleanup.reviewActive) {
      e.preventDefault();
      lightbox.toggleCurrentSelect();
    }
  } else if (e.key === "z" || e.key === "Z") {
    e.preventDefault();
    toggleZoom();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeyDown, true);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeyDown, true);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="lightbox.isOpen && lightbox.currentEntry"
      class="fixed inset-0 z-[80] flex flex-col text-[#FAF6EE]"
      :class="cleanup.reviewActive ? 'bg-[var(--card-dark)]' : 'bg-[rgba(18,17,14,0.92)] backdrop-blur-[6px]'"
      role="dialog"
      aria-modal="true"
      :aria-label="cleanup.reviewActive ? lightbox.title : '高清大图查看'"
      @click.self="!cleanup.reviewActive && lightbox.close()"
    >
      <!-- 顶部操作栏 -->
      <header
        data-tauri-drag-region
        :class="{ 'pl-[84px]!': nativeWindow && !settingsStore.isWindows }"
        :inert="cleanup.savingReview"
        class="flex shrink-0 items-center justify-between gap-3 border-b border-white/10 bg-black/25 px-5 py-3"
      >
        <div class="flex min-w-0 items-center gap-2.5">
          <span
            class="serif-num shrink-0 rounded-full bg-white/12 px-2.5 py-0.5 text-[12px] font-bold text-[#F3EAD8]"
          >
            {{ grid ? lightbox.entries.length : lightbox.currentIndex + 1 }} / {{ total }}
          </span>
          <span
            v-if="lightbox.title"
            :title="cleanup.reviewActive ? cleanup.customModalSubtitle ?? lightbox.title : lightbox.title"
            class="max-w-[26vw] truncate text-[12.5px] font-semibold text-[#C8BFA9]"
          >
            {{ lightbox.title }}
          </span>
          <span v-if="!grid" class="truncate text-[14px] font-bold text-[#FCF9F2]">
            {{ lightbox.currentEntry.asset.filename }}
          </span>
          <span
            v-if="!grid && lightbox.currentEntry.badgeText"
            class="shrink-0 rounded-full bg-[#3A352A] px-2.5 py-0.5 text-[11px] font-semibold text-[#E8C978]"
          >
            {{ lightbox.currentEntry.badgeText }}
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-2">
          <button
            v-if="cleanup.reviewActive && !confirming && total > 1"
            class="cursor-pointer rounded-full border border-white/20 px-3 py-1 text-xs hover:bg-white/10"
            @click="grid = !grid"
          >{{ grid ? "返回大图" : "网格浏览" }}</button>
          <button
            v-if="!grid && lightbox.currentEntry.asset.mediaType === 'image'"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border px-3 py-1 text-[12px] font-semibold transition"
            :class="
              ocrPanelOpen
                ? 'border-[#E0BC64] bg-[#3A311E] text-[#F5D98B]'
                : 'border-white/18 bg-white/10 text-[#FAF6EE] hover:bg-white/20'
            "
            @click="toggleOcrPanel"
          >
            {{ ocrPanelOpen ? "收起文字" : "提取文字" }}
          </button>

          <button
            v-if="!grid"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-white/18 bg-white/10 px-3 py-1 text-[12px] font-semibold text-[#FAF6EE] transition hover:bg-white/20"
            @click="toggleZoom"
          >
            {{ zoomed ? "1x 适合屏幕" : "2x 放大细节" }}
          </button>

          <button
            v-if="lightbox.canToggleSelect && !cleanup.reviewActive"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full px-3.5 py-1 text-[12px] font-bold transition"
            :class="
              lightbox.isCurrentSelected
                ? 'bg-[var(--accent-red)] text-white hover:opacity-90'
                : 'border border-white/20 bg-white/12 text-[#FAF6EE] hover:bg-white/20'
            "
            @click="lightbox.toggleCurrentSelect"
          >
            {{ lightbox.isCurrentSelected ? `待移${settingsStore.trashName}（点击改保留）` : "保留中（点击标待删）" }}
          </button>

          <button
            v-if="!grid && lightbox.currentEntry.asset.sourceType === 'local'"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-white/18 bg-white/10 px-3 py-1 text-[12px] font-semibold text-[#D6E6F2] transition hover:bg-white/20"
            @click="library.revealAssetInFinder(lightbox.currentEntry.asset)"
          >
            在{{ settingsStore.fileManagerName }}中显示
          </button>

          <button
            type="button"
            class="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-full border border-white/18 bg-white/10 text-[#FAF6EE] transition hover:bg-white/22"
            aria-label="关闭高清预览"
            @click="closePreview"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
        </div>
      </header>

      <ReviewGrid v-if="grid" :inert="confirming" @inspect="inspect" />
      <!-- 中央高清原比例舞台 -->
      <div
        v-else
        class="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden px-14 py-3 select-none"
        :inert="confirming"
        @click.self="!cleanup.reviewActive && lightbox.close()"
      >
        <button
          v-if="total > 1"
          type="button"
          :disabled="!lightbox.hasPrev"
          class="lightbox-nav-btn left-4"
          aria-label="上一张"
          @click.stop="lightbox.prev"
        >
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 18l-6-6 6-6" />
          </svg>
        </button>

        <div
          class="relative flex h-full w-full items-center justify-center overflow-hidden"
          :class="
            zoomed
              ? dragging
                ? 'cursor-grabbing'
                : 'cursor-grab'
              : 'cursor-zoom-in'
          "
          @pointerdown="handlePointerDown"
          @pointermove="handlePointerMove"
          @pointerup="handlePointerUp"
          @pointercancel="handlePointerUp"
          @click.self="zoomed ? handleStageImageClick() : !cleanup.reviewActive && lightbox.close()"
        >
          <AssetPreview
            v-if="!original && !painted"
            :key="lightbox.currentEntry.asset.id"
            :asset="lightbox.currentEntry.asset"
            lightbox
            :dragging="dragging"
            :transform="zoomed ? `translate(${pan.x}px, ${pan.y}px) scale(2)` : 'translate(0px, 0px) scale(1)'"
            @zoom="handleStageImageClick"
          />
          <div v-if="original || painted" class="relative h-full w-full" @click.stop="handleStageImageClick">
            <img v-for="(url, index) in [original || toHdThumbUrl(lightbox.currentEntry.asset.thumbUrl), painted].filter(Boolean)"
              :key="url" :src="url" draggable="false" :alt="index ? '上色预览' : '原图'"
              class="absolute inset-0 h-full w-full object-contain"
              :style="{ transform: zoomed ? `translate(${pan.x}px, ${pan.y}px) scale(2)` : '', clipPath: index ? `inset(0 ${100 - split}% 0 0)` : '' }"
              @error="index ? painted = '' : original = ''" />
          </div>
        </div>

        <!-- 图内文字 OCR 抽屉面板 -->
        <aside
          v-if="ocrPanelOpen"
          class="absolute top-3 right-16 bottom-3 z-20 flex w-[320px] max-w-[42vw] flex-col rounded-[16px] border border-white/16 bg-[rgba(24,22,18,0.92)] p-3.5 text-left shadow-[0_16px_40px_rgba(0,0,0,0.45)] backdrop-blur-md select-text"
          @click.stop
        >
          <div class="mb-2 flex items-center justify-between gap-2 border-b border-white/10 pb-2">
            <span class="text-[12.5px] font-bold text-[#F3EAD8]">图内文字识别</span>
            <div class="flex items-center gap-1.5">
              <button
                v-if="ocrText"
                type="button"
                class="cursor-pointer rounded-full bg-[var(--accent-gold)] px-2.5 py-0.5 text-[11px] font-bold text-[var(--ink-primary)] hover:opacity-90"
                @click="copyOcrText"
              >
                复制全部
              </button>
              <button
                type="button"
                class="cursor-pointer rounded-full border border-white/15 px-2 py-0.5 text-[11px] text-[#CFC7B5] hover:bg-white/10"
                @click="ocrPanelOpen = false"
              >
                关闭
              </button>
            </div>
          </div>
          <div class="min-h-0 flex-1 overflow-y-auto text-[12.5px] leading-[1.6] whitespace-pre-wrap text-[#ECE5D5]">
            <div v-if="ocrLoading" class="py-6 text-center text-[#B8B09E]">正在本地识别图内文字…</div>
            <div v-else-if="ocrError" class="text-[#F5B5AA]">{{ ocrError }}</div>
            <template v-else-if="ocrText">{{ ocrText }}</template>
            <div v-else class="py-6 text-center text-[#9E9686]">未在该图片中识别到清晰文字</div>
          </div>
        </aside>

        <button
          v-if="total > 1"
          type="button"
          :disabled="!lightbox.hasNext && !(cleanup.reviewActive && cleanup.modalHasMore)"
          class="lightbox-nav-btn right-4"
          aria-label="下一张"
          @click.stop="advance"
        >
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
            <path d="M9 18l6-6-6-6" />
          </svg>
        </button>
      </div>

      <!-- 底部元信息与胶片缩略条 -->
      <footer
        class="flex shrink-0 flex-col gap-2.5 border-t border-white/10 bg-black/35 px-5 py-3"
      >
        <StudioTools v-if="studioAsset" v-show="!confirming" :key="studioAsset.id" :asset="studioAsset"
          :entries="studioEntries" :zoomed="zoomed" @display="display" @lock="working = $event" />
        <div v-if="cleanup.reviewActive && cleanup.modalError" class="text-center text-xs">
          后续项目加载失败
          <button class="cursor-pointer text-[var(--accent-gold)]" @click="cleanup.loadModalPage">重试</button>
        </div>
        <div v-if="grid" class="text-xs text-[#CFC7B5]">
          已加载 {{ lightbox.entries.length }} / {{ total }} 项 · 点击查看大图
          <span v-if="cleanup.modalLoading"> · 加载中…</span>
        </div>
        <div v-else class="flex flex-wrap items-center justify-between gap-2 text-[12px] text-[#CFC7B5]">
          <div class="flex flex-wrap items-center gap-2">
            <span>{{ formatDateTime(lightbox.currentEntry.asset.takenAt) }}</span>
            <span v-if="cleanup.reviewActive && lightbox.currentEntry.asset.reviewed">· 已整理</span>
            <span v-if="formatResolution(lightbox.currentEntry.asset.width, lightbox.currentEntry.asset.height)">
              · {{ formatResolution(lightbox.currentEntry.asset.width, lightbox.currentEntry.asset.height) }}
            </span>
            <span v-if="lightbox.currentEntry.asset.duration > 0">
              · {{ formatDuration(lightbox.currentEntry.asset.duration) }}
            </span>
            <span class="serif-num">· {{ formatBytes(lightbox.currentEntry.asset.fileSize) }}</span>
            <span
              v-if="lightbox.currentEntry.asset.isCloudOnly && !original"
              class="rounded-full bg-[#2C465E] px-2 py-0.5 text-[10.5px] font-semibold text-[#CBE3F7]"
            >
              iCloud · 预览图
            </span>
            <span
              v-for="tag in lightbox.currentEntry.reasonTags || []"
              :key="tag"
              class="rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] text-[#EBE4D3]"
            >
              {{ tag }}
            </span>
            <span
              v-if="lightbox.currentEntry.asset.utilityReason"
              class="rounded-full bg-[#4F2620] px-2 py-0.5 text-[10.5px] text-[#F5C5BC]"
            >
              {{ lightbox.currentEntry.asset.utilityReason }}
            </span>
          </div>

          <span v-if="cleanup.reviewActive" class="text-[11px] text-[#C8BFA9]">
            <template v-if="cleanup.modalLoading">正在加载更多…</template>
            <template v-else>← → 切换 · Z 放大 · Esc {{ confirming ? "返回" : "退出" }}</template>
          </span>
          <span v-else class="text-[11px] text-[#9B9384]">
            {{
              lightbox.entries.length > 1
                ? lightbox.canToggleSelect
                  ? "← → 切换候选 · Space 保留/待删 · Z 放大细节 · Esc 关闭"
                  : "← → 切换照片 · Z 放大细节 · Esc 关闭"
                : "Z 放大细节 · Esc 关闭"
            }}
          </span>
        </div>

        <div
          v-if="!grid && filmstripItems.length > 1"
          ref="filmstrip"
          class="flex items-center gap-2 overflow-x-auto py-0.5"
          :inert="confirming"
        >
          <button
            v-for="item in filmstripItems"
            :key="item.entry.asset.id"
            type="button"
            class="relative first:ml-auto last:mr-auto h-12 w-14 shrink-0 cursor-pointer overflow-hidden rounded-[8px] border-2 bg-[#23211C] transition"
            :class="
              item.index === lightbox.currentIndex
                ? 'scale-105 border-[#E0BC64] shadow-[0_0_0_2px_rgba(224,188,100,0.35)]'
                : lightbox.isAssetSelected(item.entry.asset.id)
                  ? 'border-[var(--accent-red)] opacity-85'
                  : 'border-white/15 opacity-60 hover:opacity-95'
            "
            :aria-current="item.index === lightbox.currentIndex"
            :title="item.entry.asset.filename"
            @click="lightbox.jumpTo(item.index)"
          >
            <ThumbImage
              :src="item.entry.asset.thumbUrl"
              :alt="item.entry.asset.filename"
              img-class="object-cover"
              compact
            />
            <span
              v-if="cleanup.reviewActive && (cleanup.keptIds.has(item.entry.asset.id) || lightbox.isAssetSelected(item.entry.asset.id))"
              class="absolute right-0 bottom-0 rounded-tl-md px-1 text-[10px] font-bold text-white"
              :class="cleanup.keptIds.has(item.entry.asset.id) ? 'bg-[#34674F]' : 'bg-[var(--accent-red)]'"
            >{{ cleanup.keptIds.has(item.entry.asset.id) ? "保留" : selectedLabel }}</span>
          </button>
        </div>
        <div v-if="cleanup.reviewActive" class="review-bar" :inert="cleanup.savingReview || working">
          <template v-if="confirming">
            <div aria-live="polite" class="flex-1">
              保留并标为已整理 {{ cleanup.keptIds.size }} 项 · {{ selectedLabel }} {{ cleanup.selectedIds.size }} 项 ·
              跳过 {{ total - decidedCount }} 项
              <div v-if="cleanup.selectedIds.size" class="mt-1 text-xs text-[#CFC7B5]">
                移入{{ settingsStore.trashName }}预计释放本地 {{ formatBytes(cleanup.selectedLocalBytes) }}
                <template v-if="cleanup.selectedCloudBytes"> · iCloud {{ formatBytes(cleanup.selectedCloudBytes) }}</template>
              </div>
            </div>
            <button @click="confirming = false">返回查看</button>
            <button v-if="live && cleanup.selectedIds.size" @click="cleanup.saveReview(true)">确认转静态瘦身</button>
            <button class="submit" :class="{ danger: cleanup.selectedIds.size }" @click="cleanup.saveReview()">
              {{ cleanup.savingReview ? "正在保存…" : cleanup.selectedIds.size ? `确认移入${settingsStore.trashName}` : "确认保留" }}
            </button>
          </template>
          <template v-else>
            <div class="flex-1 text-[#CFC7B5]" aria-live="polite">
              保留 {{ cleanup.keptIds.size }} · {{ selectedLabel }} {{ cleanup.selectedIds.size }}
              <span v-if="cleanup.selectedIds.size">（{{ formatBytes(cleanup.selectedTotalBytes) }}）</span>
            </div>
            <template v-if="grid">
              <button :disabled="decidedCount === lightbox.entries.length" @click="cleanup.markLoaded('keep')">保留其余 {{ lightbox.entries.length - decidedCount }} 项</button>
              <button :disabled="decidedCount === lightbox.entries.length" @click="cleanup.markLoaded('trash')">{{ live ? "选中" : "标待删" }}其余 {{ lightbox.entries.length - decidedCount }} 项</button>
              <button :disabled="!decidedCount" @click="cleanup.markLoaded('skip')">清空标记</button>
            </template>
            <template v-else>
              <button :aria-pressed="cleanup.keptIds.has(lightbox.currentEntry.asset.id)" @click="decide('keep')">
                保留 <kbd>K</kbd>
              </button>
              <button class="trash" :aria-pressed="lightbox.isCurrentSelected" @click="decide('trash')">
                {{ live ? "选中" : "待删" }} <kbd>D</kbd>
              </button>
              <button :disabled="!lightbox.isCurrentSelected && !cleanup.keptIds.has(lightbox.currentEntry.asset.id)" @click="decide('skip')">
                取消标记
              </button>
            </template>
            <div class="flex flex-1 justify-end">
              <button class="submit" :disabled="!decidedCount" @click="confirming = true">完成整理</button>
            </div>
          </template>
        </div>
      </footer>
    </div>
  </Teleport>
</template>

<style scoped>
.review-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  font-size: 13px;
  font-variant-numeric: tabular-nums;
}

.review-bar button {
  cursor: pointer;
  background: rgb(255 255 255 / 9%);
  border: 1px solid rgb(255 255 255 / 18%);
  border-radius: 10px;
  padding: 8px 16px;
  font-weight: 600;
  white-space: nowrap;
}

.review-bar button:hover:not(:disabled) {
  filter: brightness(1.25);
  border-color: currentColor;
}

.review-bar button:disabled {
  cursor: default;
  opacity: 0.45;
}

.review-bar kbd {
  margin-left: 8px;
  opacity: 0.75;
}

.review-bar [aria-pressed="true"] {
  background: #34674F;
}

.review-bar .submit {
  background: var(--accent-gold);
  color: var(--ink-primary);
}

.review-bar .trash[aria-pressed="true"],
.review-bar .danger {
  background: var(--accent-red);
  color: white;
}

.lightbox-nav-btn {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  width: 42px;
  height: 42px;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.22);
  background: rgba(24, 22, 18, 0.72);
  color: #FAF6EE;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background-color 0.15s ease, opacity 0.15s ease;
  z-index: 5;
}

.lightbox-nav-btn:hover:not(:disabled) {
  background: rgba(169, 81, 64, 0.9);
}

.lightbox-nav-btn:disabled {
  opacity: 0.25;
  cursor: not-allowed;
}
</style>
