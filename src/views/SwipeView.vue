<script setup lang="ts">
import { decideSwipeKeyAction } from "@/utils/stateInvariants";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useCleanupStore } from "@/stores/cleanup";
import AssetPreview from "@/components/gallery/AssetPreview.vue";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
import { tauriInvoke } from "@/api/tauri";
import { basicTagLabels, contentTagLabels, type CategoryKey, type MediaAssetDto } from "@/types/media";
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatResolution,
  toHdThumbUrl
} from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();

const animClass = ref("");
const filterPanel = ref<HTMLDetailsElement>();
function closeOutside(event: MouseEvent) {
  const panel = filterPanel.value;
  if (panel && !panel.contains(event.target as Node)) panel.open = false;
}

const sliceOptions: Array<{ key: CategoryKey; label: string }> = [
  { key: "smart_recommend", label: "AI 猜你想删" },
  { key: "unreviewed", label: "待整理" },
  { key: "random", label: "随机 10 项" },
  { key: "week", label: "本周新增" },
  { key: "screenshots", label: "系统截图" },
  { key: "videos", label: "视频" },
  { key: "all", label: "全部" }
];

const currentAsset = computed(() => cleanup.currentSwipeAsset);
const availableTags = computed(() => settingsStore.semantic.count || settingsStore.semantic.enabled || library.isDemoMode
  ? contentTagLabels : basicTagLabels);
const searching = ref(false);

async function findSimilar() {
  const asset = currentAsset.value;
  if (!asset || searching.value) return;
  searching.value = true;
  try {
    const photos = await tauriInvoke<MediaAssetDto[]>("semantic_neighbors", { assetId: asset.id });
    if (currentAsset.value?.id !== asset.id || library.activeView !== "swipe") return;
    if (!photos.length) return library.showToast("暂时没有找到内容相似的照片");
    lightbox.open({
      title: "内容相似 · 仅供浏览",
      entries: [asset, ...photos].map((item, i) => ({ asset: item, badgeText: i ? "内容相似" : "参考照片" })),
      startIndex: 1
    });
  } catch (err) {
    library.showToast(String(err));
  } finally {
    searching.value = false;
  }
}

const isCurrentMarked = computed(() =>
  currentAsset.value
    ? cleanup.swipeMarkedIds.includes(currentAsset.value.id)
    : false
);

watch(
  () => currentAsset.value?.id,
  () => {
    const deck = cleanup.swipeDeck;
    if (deck.length > 1) {
      for (const offset of [1, 2]) {
        const next = deck[(cleanup.swipeIndex + offset) % deck.length];
        if (next) {
          const preload = new Image();
          preload.src = toHdThumbUrl(next.thumbUrl);
        }
      }
    }
  },
  { immediate: true }
);

let animTimer: ReturnType<typeof setTimeout> | null = null;
let deletingDirect = false;

function runAnimated(cls: string, action: () => void | Promise<unknown>) {
  if (animClass.value || cleanup.swipeLoading) return;
  const id = currentAsset.value?.id;
  animClass.value = cls;
  if (animTimer) clearTimeout(animTimer);
  animTimer = setTimeout(async () => {
    animTimer = null;
    try {
      if (id === currentAsset.value?.id) await action();
    } finally {
      animClass.value = "";
    }
  }, 150);
}

function handlePrev() {
  if (cleanup.swipeDeck.length <= 1) return;
  runAnimated("anim-right", () => cleanup.swipePrev());
}

function handleNext() {
  if (cleanup.swipeDeck.length <= 1) return;
  runAnimated("anim-left", () => cleanup.swipeNext());
}

function handleKeepCurrent() {
  if (!currentAsset.value) return;
  runAnimated("anim-right", () => cleanup.swipeKeepCurrent());
}

function handleToggleLock() {
  if (!currentAsset.value) return;
  const cat = cleanup.swipeFilterCategory;
  const willRemove =
    !currentAsset.value.isLocked &&
    (cat === "smart_recommend" ||
      cat === "unreviewed" ||
      (cat === "random" && settingsStore.settings.scanUnreviewedOnly));
  if (willRemove) {
    runAnimated("anim-right", () => cleanup.swipeToggleLockCurrent());
  } else {
    void cleanup.swipeToggleLockCurrent();
  }
}

function handleToggleMark() {
  if (!currentAsset.value) return;
  runAnimated("anim-up", () => cleanup.swipeToggleMarkCurrent());
}

async function handleDeleteDirect() {
  if (!currentAsset.value || deletingDirect) return;
  deletingDirect = true;
  try {
    const deleted = await cleanup.swipeDeleteCurrentDirect();
    if (deleted) {
      animClass.value = "anim-down";
      if (animTimer) clearTimeout(animTimer);
      animTimer = setTimeout(() => {
        animTimer = null;
        animClass.value = "";
      }, 150);
    }
  } finally {
    deletingDirect = false;
  }
}

function openSwipeLightbox() {
  if (cleanup.swipeDeck.length === 0) return;
  lightbox.open({
    title: "划一划预览",
    entries: cleanup.swipeDeck.map((asset) => ({ asset })),
    startIndex: cleanup.swipeIndex,
    isSelected: (id) => cleanup.swipeMarkedIds.includes(id),
    onToggleSelect: (id) => {
      if (cleanup.swipeMarkedIds.includes(id)) {
        cleanup.swipeMarkedIds = cleanup.swipeMarkedIds.filter((i) => i !== id);
      } else {
        cleanup.swipeMarkedIds = [...cleanup.swipeMarkedIds, id];
      }
    }
  });
}

function onKeyDown(e: KeyboardEvent) {
  if (library.activeView !== "swipe") return;
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const inputFocused =
    e.target instanceof HTMLElement &&
    (e.target.isContentEditable ||
      e.target.tagName === "INPUT" ||
      e.target.tagName === "TEXTAREA" ||
      e.target.tagName === "SELECT");
  const decision = decideSwipeKeyAction(e.key, {
    defaultPrevented: e.defaultPrevented,
    isComposing: e.isComposing,
    lightboxOpen: lightbox.isOpen,
    studioWorking: false,
    cleanupModalOpen: cleanup.modalOpen,
    settingsOpen: settingsStore.settingsModalOpen,
    scanSourceOpen: settingsStore.scanSourceModalOpen,
    domModalOpen: Boolean(document.querySelector('dialog[open], [data-modal-open="true"]')),
    swipeFilterOpen: Boolean(filterPanel.value?.open),
    inputFocused
  });
  if (decision === "ignore") return;
  if (decision === "close_filter") {
    e.preventDefault();
    if (filterPanel.value) filterPanel.value.open = false;
    return;
  }
  if (e.target instanceof Element && e.target.closest("details") && e.key === " ") return;

  if (e.key === "ArrowLeft") {
    e.preventDefault();
    handlePrev();
  } else if (e.key === "ArrowRight") {
    e.preventDefault();
    handleNext();
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    handleToggleMark();
  } else if (e.key === "ArrowDown") {
    e.preventDefault();
    handleDeleteDirect();
  } else if (e.key === " ") {
    e.preventDefault();
    handleKeepCurrent();
  } else if (e.key === "l" || e.key === "L") {
    e.preventDefault();
    handleToggleLock();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeyDown);
  document.addEventListener("click", closeOutside);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeyDown);
  document.removeEventListener("click", closeOutside);
});
</script>

<template>
  <div class="flex flex-1 flex-col gap-2">
    <!-- 切片范围切换条 -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="inline-flex flex-wrap rounded-full border border-[var(--card-border)] bg-[var(--card-light)] p-1">
        <button
          v-for="opt in sliceOptions"
          :key="opt.key"
          type="button"
          class="cursor-pointer rounded-full px-3 py-1 text-[12px] font-bold transition"
          :class="
            cleanup.swipeFilterCategory === opt.key
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
          "
          @click="cleanup.refreshSwipeDeck(opt.key)"
        >
          {{ opt.label }}
        </button>
      </div>

      <details v-if="cleanup.swipeFilterCategory !== 'videos'" ref="filterPanel" class="relative mr-auto">
        <summary
          class="flex cursor-pointer list-none items-center gap-1.5 rounded-full border border-[var(--card-border)] px-3 py-1.5 text-xs font-bold"
          :class="cleanup.swipeTags.length ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]' : 'bg-[var(--card-light)]'"
        >
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
            <path d="M2 3h12M4.5 8h7M7 13h2"/>
          </svg>
          {{ cleanup.swipeTags.length ? contentTagLabels[cleanup.swipeTags[0]] : "分类筛选" }}
          <span v-if="cleanup.swipeTags.length > 1">+{{ cleanup.swipeTags.length - 1 }}</span>
          <span aria-hidden="true">⌄</span>
        </summary>
        <div class="absolute top-full right-0 z-30 mt-2 w-[316px] rounded-2xl border border-[var(--card-border)] bg-[var(--card-light)] p-4 text-xs shadow-xl">
          <div class="mb-3 flex items-center justify-between">
            <strong>分类筛选 · 符合任一项</strong>
            <button type="button" class="cursor-pointer text-[var(--accent-blue)]" @click="cleanup.toggleSwipeTag()">重置</button>
          </div>
          <div class="flex max-h-[38vh] flex-wrap gap-1.5 overflow-y-auto">
            <button
              v-for="(label, tag) in availableTags" :key="tag" type="button"
              class="cursor-pointer rounded-lg border border-[var(--card-border)] px-2.5 py-1.5 font-semibold"
              :class="cleanup.swipeTags.includes(tag) ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]' : 'hover:bg-black/5'"
              :aria-pressed="cleanup.swipeTags.includes(tag)"
              @click="cleanup.toggleSwipeTag(tag)"
            >{{ label }}</button>
          </div>
          <div class="mt-3 flex items-center gap-3">
            <span class="flex-1 leading-5 text-[var(--ink-muted)]">
              {{ !library.isDemoMode && !settingsStore.semantic.enabled && !settingsStore.settings.enableVisionAi ? "开启 Vision AI 并重新扫描，可识别画面和截图文字。" : "仅清理当前列表中已标记的照片。" }}
            </span>
            <button type="button" class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-2 font-bold text-[var(--ink-on-dark)]" @click="filterPanel && (filterPanel.open = false)">完成</button>
          </div>
        </div>
      </details>
      <button
        v-if="currentAsset && currentAsset.sourceType === 'local'"
        type="button"
        class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[var(--card-light)] px-3 py-1 text-[12px] font-semibold text-[var(--accent-blue)] hover:bg-[#F7F2E6]"
        @click="library.revealAssetInFinder(currentAsset)"
      >
        在{{ settingsStore.fileManagerName }}中显示
      </button>
    </div>

    <!-- Dark Gallery Photo Stage -->
    <div
      class="relative flex flex-1 flex-col gap-2 overflow-hidden rounded-[16px] bg-[#181714] px-3 py-2.5 text-[var(--ink-on-dark)] shadow-[0_10px_26px_rgba(24,22,18,0.16)]"
    >
      <div class="flex items-center gap-3 text-[12px] whitespace-nowrap text-[var(--ink-on-dark-muted)]">
        <span class="flex-1 truncate font-medium">
          {{ currentAsset ? currentAsset.filename : "划一划" }}
        </span>
        <button v-if="currentAsset"
          type="button"
          class="inline-flex cursor-pointer items-center gap-1 text-[var(--accent-gold)] hover:underline"
          title="以原比例高清大图查看（支持 ← → 切换与 Z 放大细节）"
          @click.stop="openSwipeLightbox"
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7" />
            <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
          </svg>
          <span>放大查看</span>
        </button>
        <button v-if="settingsStore.semantic.count && currentAsset?.mediaType === 'image'" type="button"
          class="cursor-pointer text-[var(--accent-gold)]" :disabled="searching" @click="findSimilar">
          {{ searching ? "查找中…" : "找相似" }}
        </button>
        <button
          v-if="cleanup.swipeFilterCategory === 'smart_recommend' || cleanup.swipeFilterCategory === 'random'"
          type="button"
          class="cursor-pointer text-[var(--accent-gold)] hover:underline"
          :disabled="cleanup.swipeLoading"
          @click="cleanup.refreshSwipeDeck(cleanup.swipeFilterCategory)"
        >
          {{ cleanup.swipeLoading ? "抽取中…" : "换一批" }}
        </button>
        <button v-if="cleanup.swipeHasMore" type="button" class="cursor-pointer text-[var(--accent-gold)]" :disabled="cleanup.swipeLoading" @click="cleanup.loadSwipePage()">
          {{ cleanup.swipeLoading ? "加载中…" : "加载更多" }}
        </button>
        <span class="rounded-full bg-[rgba(255,250,238,0.1)] px-2.5 py-0.5 font-semibold text-[var(--ink-on-dark)]">
          {{
            currentAsset
              ? `${cleanup.swipeIndex + 1} / ${cleanup.swipeDeck.length}`
              : "0 / 0"
          }}
        </span>
      </div>

      <div class="relative flex min-h-[220px] flex-1 items-center justify-center">
        <button
          type="button"
          class="swipe-nav-arrow left-1"
          aria-label="上一张"
          @click="handlePrev"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 18l-6-6 6-6" />
          </svg>
        </button>

        <div
          class="swipe-photo-frame"
          :class="[animClass, { 'is-marked': isCurrentMarked }]"
        >
          <span v-if="isCurrentMarked" class="swipe-mark-stamp">已标记待删</span>

          <template v-if="currentAsset">
            <AssetPreview :key="currentAsset.id" :asset="currentAsset" />
          </template>
          <div
            v-else
            class="flex h-full w-full flex-col items-center justify-center gap-2 bg-[#24221D] text-[#EAE3D2]"
          >
            <div class="text-[32px]">🐾</div>
            <div class="text-[15px] font-bold">
              {{ library.overview.totalCount === 0 ? "尚未导入任何照片" : cleanup.swipeLoading ? "正在读取…" : cleanup.swipeTags.length ? "没有符合所选分类的照片" : "这一批照片已经划完啦" }}
            </div>
            <button
              v-if="library.overview.totalCount === 0"
              type="button"
              class="mt-1 cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-1.5 text-[12px] font-bold text-white"
              @click="settingsStore.openScanSourceModal"
            >
              导入照片源
            </button>
            <div v-else class="text-[12px] text-[#9D978B]">
              <button v-if="cleanup.swipeTags.length" type="button" class="cursor-pointer text-[var(--accent-gold)]" @click="cleanup.toggleSwipeTag()">清除分类筛选</button>
              <span v-else>可切换上方范围或导入更多本地文件夹</span>
            </div>
          </div>
        </div>

        <button
          type="button"
          class="swipe-nav-arrow right-1"
          aria-label="下一张"
          @click="handleNext"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="M9 18l6-6-6-6" />
          </svg>
        </button>
      </div>

      <div class="flex flex-wrap items-center justify-center gap-y-1 text-center text-[12.5px] text-[#D7D1C5]">
        <template v-if="currentAsset">
          <span
            v-if="currentAsset.isLocked"
            class="mr-1.5 rounded-md bg-[#476633]/40 px-2 py-0.5 text-[11.5px] font-semibold text-[#C6E5B0]"
          >
            已永久锁定
          </span>
          <span
            v-for="reason in currentAsset.recommendReasons || []"
            :key="reason"
            class="mr-1.5 rounded-md bg-[#A95140]/30 px-2 py-0.5 text-[11.5px] font-semibold text-[#F6C3B8]"
          >
            {{ reason }}
          </span>
          <span v-for="tag in currentAsset.contentTags" :key="tag" class="mr-1.5 rounded-md bg-white/10 px-2 py-0.5 text-[var(--accent-gold)]">{{ contentTagLabels[tag] }}</span>
          <span>
            {{ formatDateTime(currentAsset.takenAt) }} ·
            <template v-if="formatResolution(currentAsset.width, currentAsset.height)">
              {{ formatResolution(currentAsset.width, currentAsset.height) }} ·
            </template>
            <template v-if="currentAsset.duration > 0">
              {{ formatDuration(currentAsset.duration) }} ·
            </template>
            {{ formatBytes(currentAsset.fileSize) }}
            <span v-if="(currentAsset.keepCount ?? 0) > 0" class="ml-1.5 text-[#A9B89E]">
              · 已保留 {{ currentAsset.keepCount }} 次
            </span>
            <span v-if="currentAsset.isCloudOnly" class="ml-1.5 text-[var(--accent-gold)]">
              · iCloud 云端
            </span>
          </span>
        </template>
        <template v-else>可切换范围或分类继续整理</template>
      </div>

      <div class="flex flex-wrap items-center justify-center gap-2.5">
        <button type="button" class="swipe-key-btn" @click="handlePrev">
          <span class="keycap">←</span>
          <span>上一张</span>
        </button>
        <button type="button" class="swipe-key-btn" @click="handleKeepCurrent">
          <span class="keycap">Space</span>
          <span>保留（进冷却）</span>
        </button>
        <button
          type="button"
          class="swipe-key-btn"
          :class="{ 'lock-active': currentAsset?.isLocked }"
          @click="handleToggleLock"
        >
          <span class="keycap">L</span>
          <span>{{ currentAsset?.isLocked ? "取消锁定" : "永久锁定" }}</span>
        </button>
        <button
          type="button"
          class="swipe-key-btn"
          :class="{ 'mark-active': isCurrentMarked }"
          @click="handleToggleMark"
        >
          <span class="keycap">↑</span>
          <span>{{ isCurrentMarked ? "取消标记" : "标记待删" }}</span>
        </button>
        <button type="button" class="swipe-key-btn del-action" @click="handleDeleteDirect">
          <span class="keycap">↓</span>
          <span>移入{{ settingsStore.trashName }}</span>
        </button>
        <button type="button" class="swipe-key-btn" @click="handleNext">
          <span class="keycap">→</span>
          <span>下一张</span>
        </button>
      </div>
    </div>

    <!-- 固定一行，避免标记时预览尺寸跳动 -->
    <div class="flex items-center gap-3 rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3">
      <div class="shrink-0 text-xs font-bold">
        <div>当前列表待清理</div>
        <div class="mt-0.5 text-[var(--accent-red)]">
          {{ cleanup.markedSwipeAssets.length }} 张 · {{ formatBytes(cleanup.markedSwipeBytes) }}
        </div>
      </div>
      <div class="flex h-16 min-w-0 flex-1 items-center gap-2 overflow-x-auto">
        <span v-if="!cleanup.markedSwipeAssets.length" class="text-xs text-[var(--ink-muted)]">
          按 ↑ 标记待删，点击缩略图可回看
        </span>
        <div
          v-for="item in cleanup.markedSwipeAssets"
          :key="item.id"
          class="relative flex w-[56px] shrink-0 cursor-pointer flex-col items-center gap-1"
          :title="`点击查看 ${item.filename} · ${formatBytes(item.fileSize)}`"
          @click="cleanup.swipeJumpTo(item.id)"
        >
          <button
            type="button"
            class="absolute -top-1.5 -right-0.5 z-10 inline-flex h-[18px] w-[18px] cursor-pointer items-center justify-center rounded-full border-[1.5px] border-[var(--card-light)] bg-[var(--card-dark)] text-[11px] leading-none text-[#FFFDF8]"
            aria-label="取消标记"
            @click.stop="cleanup.swipeUnmark(item.id)"
          >
            ×
          </button>
          <div class="h-10 w-[52px] overflow-hidden rounded-[10px] border-2 border-[var(--accent-red)] bg-[#23211C] shadow-sm">
            <ThumbImage :src="item.thumbUrl" :alt="item.filename" img-class="object-cover" compact />
          </div>
        </div>
      </div>
      <button
        v-if="cleanup.markedSwipeAssets.length"
        type="button"
        class="cursor-pointer text-xs text-[var(--ink-secondary)] hover:underline"
        @click="cleanup.swipeClearMarked"
      >
        清空标记
      </button>
      <button
        type="button"
        :disabled="cleanup.markedSwipeAssets.length === 0"
        class="inline-flex cursor-pointer items-center gap-2 rounded-full bg-[var(--card-dark)] px-4 py-2 text-[13.5px] font-bold text-[var(--ink-on-dark)] transition hover:-translate-y-0.5 hover:bg-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45 disabled:hover:translate-y-0 disabled:hover:bg-[var(--card-dark)]"
        @click="cleanup.finishSwipeMarkedCleanup"
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
          <path d="M3 6h18" />
          <path d="M8 6V4h8v2" />
          <path d="M19 6l-1 14H6L5 6" />
        </svg>
        <span>完成整理{{ cleanup.markedSwipeAssets.length ? ` · 清理 ${cleanup.markedSwipeAssets.length} 张` : "" }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.swipe-nav-arrow {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  width: 36px;
  height: 36px;
  border-radius: 50%;
  border: 1px solid rgba(255, 250, 238, 0.16);
  background: rgba(28, 27, 23, 0.72);
  color: var(--ink-on-dark);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  z-index: 4;
  transition: all 0.15s ease;
}

.swipe-nav-arrow:hover {
  background: rgba(255, 250, 238, 0.18);
  transform: translateY(-50%) scale(1.06);
}

.swipe-photo-frame {
  position: absolute;
  inset: 0 46px;
  border-radius: 6px;
  overflow: hidden;
  border: 2px solid transparent;
  transition: transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease, border-color 0.2s ease;
}

.swipe-photo-frame.is-marked {
  border-color: var(--accent-red);
  box-shadow: 0 0 0 3px rgba(169, 81, 64, 0.32), 0 12px 28px rgba(0, 0, 0, 0.42);
}

.swipe-photo-frame.anim-left {
  transform: translateX(-38px) rotate(-2deg);
  opacity: 0.2;
}
.swipe-photo-frame.anim-right {
  transform: translateX(38px) rotate(2deg);
  opacity: 0.2;
}
.swipe-photo-frame.anim-up {
  transform: translateY(-16px) scale(1.02);
}
.swipe-photo-frame.anim-down {
  transform: translateY(42px) scale(0.9);
  opacity: 0;
}

.swipe-mark-stamp {
  position: absolute;
  top: 12px;
  right: 12px;
  background: var(--accent-red);
  color: #FFFDF8;
  font-size: 12px;
  font-weight: 700;
  padding: 4px 11px;
  border-radius: 999px;
  box-shadow: 0 4px 12px rgba(169, 81, 64, 0.45);
  z-index: 3;
}

.swipe-key-btn {
  border: 1px solid rgba(255, 250, 238, 0.16);
  background: rgba(255, 250, 238, 0.07);
  color: var(--ink-on-dark);
  border-radius: 10px;
  padding: 6px 12px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  transition: all 0.15s ease;
}

.swipe-key-btn:hover {
  background: rgba(255, 250, 238, 0.15);
}

.swipe-key-btn.mark-active {
  background: var(--accent-gold);
  border-color: var(--accent-gold);
  color: var(--ink-primary);
}

.swipe-key-btn.lock-active {
  background: rgba(94, 134, 72, 0.28);
  border-color: rgba(154, 198, 128, 0.55);
  color: #D6F0C4;
}

.swipe-key-btn.del-action {
  border-color: rgba(212, 102, 82, 0.45);
  color: #F4A698;
}

.swipe-key-btn.del-action:hover {
  background: var(--accent-red);
  border-color: var(--accent-red);
  color: #FFFDF8;
}

.keycap {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 5px;
  border-radius: 5px;
  background: rgba(255, 250, 238, 0.14);
  font-size: 11px;
  font-weight: 700;
}

.swipe-key-btn.mark-active .keycap {
  background: rgba(30, 29, 25, 0.14);
}
</style>
