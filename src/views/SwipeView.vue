<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useCleanupStore } from "@/stores/cleanup";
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
const imageLoaded = ref(false);
const filterPanel = ref<HTMLDetailsElement>();
function closeOutside(event: MouseEvent) {
  const panel = filterPanel.value;
  if (panel && !panel.contains(event.target as Node)) panel.open = false;
}

const sliceOptions: Array<{ key: CategoryKey; label: string }> = [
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
    imageLoaded.value = false;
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

function runAnimated(cls: string, action: () => void | Promise<void>) {
  if (animClass.value || cleanup.swipeLoading) return;
  const id = currentAsset.value?.id;
  animClass.value = cls;
  setTimeout(async () => {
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

function handleToggleMark() {
  if (!currentAsset.value) return;
  runAnimated("anim-up", () => cleanup.swipeToggleMarkCurrent());
}

async function handleDeleteDirect() {
  if (!currentAsset.value) return;
  const deleted = await cleanup.swipeDeleteCurrentDirect();
  if (deleted) {
    animClass.value = "anim-down";
    setTimeout(() => {
      animClass.value = "";
    }, 150);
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
  if (filterPanel.value?.open) {
    if (e.key === "Escape") filterPanel.value.open = false;
    return;
  }
  if (e.target instanceof Element && e.target.closest("details") && e.key === " ") return;
  if (
    lightbox.isOpen ||
    cleanup.modalOpen ||
    settingsStore.settingsModalOpen ||
    settingsStore.scanSourceModalOpen
  ) {
    return;
  }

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
  <div class="flex flex-1 flex-col gap-3">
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
        在访达中显示
      </button>
    </div>

    <!-- Dark Gallery Photo Stage -->
    <div
      class="relative flex flex-col gap-2.5 overflow-hidden rounded-[20px] bg-[#181714] px-4 pt-3.5 pb-3.5 text-[var(--ink-on-dark)] shadow-[0_10px_26px_rgba(24,22,18,0.16)]"
    >
      <div class="flex items-center justify-between text-[12px] text-[var(--ink-on-dark-muted)]">
        <span class="truncate font-medium">
          {{ currentAsset ? currentAsset.filename : "划一划" }}
        </span>
        <button v-if="settingsStore.semantic.count && currentAsset?.mediaType === 'image'" type="button"
          class="ml-auto mr-3 cursor-pointer text-[var(--accent-gold)]" :disabled="searching" @click="findSimilar">
          {{ searching ? "查找中…" : "找相似" }}
        </button>
        <button v-if="cleanup.swipeHasMore" type="button" class="ml-auto mr-3 cursor-pointer text-[var(--accent-gold)]" :disabled="cleanup.swipeLoading" @click="cleanup.loadSwipePage()">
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

      <div class="relative flex h-[272px] items-center justify-center">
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
            <div
              v-if="!imageLoaded"
              class="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-[#23211C] text-[#CFC7B5]"
            >
              <span class="h-5 w-5 animate-spin rounded-full border-2 border-[#E0BC64]/35 border-t-[#E0BC64]"></span>
              <span class="text-[11.5px] font-medium">
                {{ currentAsset.mediaType === "video" ? "正在加载视频封面…" : "正在加载预览…" }}
              </span>
            </div>
            <img
              :key="currentAsset.id"
              :src="toHdThumbUrl(currentAsset.thumbUrl)"
              :alt="currentAsset.filename"
              class="h-full w-full object-cover transition-opacity duration-150"
              :class="imageLoaded ? 'opacity-100' : 'opacity-0'"
              @load="imageLoaded = true"
              @error="imageLoaded = true"
            />
            <button
              type="button"
              class="absolute right-2.5 bottom-2.5 inline-flex cursor-pointer items-center gap-1 rounded-full border border-white/20 bg-black/65 px-2.5 py-1 text-[11px] font-semibold text-[#FAF6EE] backdrop-blur-[2px] transition hover:bg-black/85"
              title="以原比例高清大图查看（支持 ← → 切换与 Z 放大细节）"
              @click.stop="openSwipeLightbox"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                <circle cx="11" cy="11" r="7" />
                <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
              </svg>
              <span>放大查看</span>
            </button>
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

      <div class="text-center text-[12.5px] text-[#D7D1C5]">
        <template v-if="currentAsset">
          <span v-for="tag in currentAsset.contentTags" :key="tag" class="mr-1.5 rounded-md bg-white/10 px-2 py-1 text-[var(--accent-gold)]">{{ contentTagLabels[tag] }}</span>
          {{ formatDateTime(currentAsset.takenAt) }} ·
          <template v-if="formatResolution(currentAsset.width, currentAsset.height)">
            {{ formatResolution(currentAsset.width, currentAsset.height) }} ·
          </template>
          <template v-if="currentAsset.duration > 0">
            {{ formatDuration(currentAsset.duration) }} ·
          </template>
          {{ formatBytes(currentAsset.fileSize) }}
          <span v-if="currentAsset.isCloudOnly" class="ml-1.5 text-[var(--accent-gold)]">
            · iCloud 云端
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
          <span>保留并标已整理</span>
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
          <span>移入废纸篓</span>
        </button>
        <button type="button" class="swipe-key-btn" @click="handleNext">
          <span class="keycap">→</span>
          <span>下一张</span>
        </button>
      </div>
    </div>

    <!-- Bottom Marked Photos List -->
    <div
      class="flex flex-col gap-2.5 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3.5"
    >
      <div class="flex items-center justify-between text-[13px]">
        <span class="inline-flex items-center gap-2 font-extrabold text-[var(--ink-primary)]">
          <span>当前列表待清理</span>
          <span
            class="rounded-full border border-[#E8CBC2] bg-[#F8ECE8] px-2 py-0.5 text-[11.5px] font-bold text-[var(--accent-red)]"
          >
            {{ cleanup.markedSwipeAssets.length }} 张 ·
            {{ formatBytes(cleanup.markedSwipeBytes) }}
          </span>
        </span>
        <button
          type="button"
          class="cursor-pointer rounded-md px-1.5 py-0.5 text-[12.5px] text-[var(--ink-muted)] hover:bg-black/5 hover:text-[var(--ink-primary)]"
          @click="cleanup.swipeClearMarked"
        >
          清空标记
        </button>
      </div>

      <div class="flex min-h-[78px] items-center gap-2.5 overflow-x-auto py-1">
        <div
          v-if="cleanup.markedSwipeAssets.length === 0"
          class="w-full py-3 text-center text-[12.5px] text-[var(--ink-muted)]"
        >
          按键盘 ↑ 或点击「标记待删」，标记的照片会汇集在这里统一安全清理
        </div>

        <div
          v-for="item in cleanup.markedSwipeAssets"
          :key="item.id"
          class="relative flex w-[74px] shrink-0 cursor-pointer flex-col items-center gap-1"
          :title="`点击查看 ${item.filename}`"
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
          <div class="h-[52px] w-[70px] overflow-hidden rounded-[10px] border-2 border-[var(--accent-red)] shadow-sm">
            <img :src="item.thumbUrl" :alt="item.filename" class="h-full w-full object-cover" />
          </div>
          <span class="whitespace-nowrap text-[10.5px] text-[var(--ink-muted)]">
            {{ formatBytes(item.fileSize) }}
          </span>
        </div>
      </div>
    </div>

    <!-- Floating Finish CTA -->
    <div class="flex justify-center pt-0.5">
      <button
        type="button"
        :disabled="cleanup.markedSwipeAssets.length === 0"
        class="inline-flex cursor-pointer items-center gap-2 rounded-full bg-[var(--card-dark)] px-6 py-2.5 text-[13.5px] font-bold text-[var(--ink-on-dark)] shadow-[0_10px_24px_rgba(28,27,23,0.24)] transition hover:-translate-y-0.5 hover:bg-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45 disabled:hover:translate-y-0 disabled:hover:bg-[var(--card-dark)]"
        @click="cleanup.finishSwipeMarkedCleanup"
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
          <path d="M3 6h18" />
          <path d="M8 6V4h8v2" />
          <path d="M19 6l-1 14H6L5 6" />
        </svg>
        <span v-if="cleanup.markedSwipeAssets.length > 0">
          完成整理 · 清理 {{ cleanup.markedSwipeAssets.length }} 张（释放
          {{ formatBytes(cleanup.markedSwipeBytes) }}）
        </span>
        <span v-else>完成整理</span>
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
  width: 420px;
  max-width: calc(100% - 104px);
  height: 256px;
  border-radius: 16px;
  overflow: hidden;
  position: relative;
  box-shadow: 0 12px 30px rgba(0, 0, 0, 0.42);
  border: 2px solid rgba(255, 250, 238, 0.12);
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
