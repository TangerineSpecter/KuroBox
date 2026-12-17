<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatResolution,
  toHdThumbUrl
} from "@/utils/format";

const library = useLibraryStore();
const lightbox = useLightboxStore();

const zoomed = ref(false);
const imageLoaded = ref(false);
const pan = ref({ x: 0, y: 0 });
const dragging = ref(false);
const dragStart = ref({ x: 0, y: 0, originX: 0, originY: 0 });
const dragMoved = ref(false);

const activeHdUrl = computed(() =>
  lightbox.currentEntry ? toHdThumbUrl(lightbox.currentEntry.asset.thumbUrl) : ""
);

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

watch(
  [() => lightbox.isOpen, () => lightbox.currentIndex],
  ([open, idx]) => {
    resetZoom();
    imageLoaded.value = false;
    if (open) {
      preloadNeighbors(idx);
    }
  }
);

function onKeyDown(e: KeyboardEvent) {
  if (!lightbox.isOpen || e.isComposing) return;
  if (e.key === "ArrowLeft") {
    e.preventDefault();
    lightbox.prev();
  } else if (e.key === "ArrowRight") {
    e.preventDefault();
    lightbox.next();
  } else if (e.key === " ") {
    if (lightbox.canToggleSelect) {
      e.preventDefault();
      lightbox.toggleCurrentSelect();
    }
  } else if (e.key === "z" || e.key === "Z") {
    e.preventDefault();
    toggleZoom();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKeyDown);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeyDown);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="lightbox.isOpen && lightbox.currentEntry"
      class="fixed inset-0 z-[80] flex flex-col bg-[rgba(18,17,14,0.92)] text-[#FAF6EE] backdrop-blur-[6px]"
      role="dialog"
      aria-modal="true"
      aria-label="高清大图查看"
      @click.self="lightbox.close"
    >
      <!-- 顶部操作栏 -->
      <header
        class="flex shrink-0 items-center justify-between gap-3 border-b border-white/10 bg-black/25 px-5 py-3"
      >
        <div class="flex min-w-0 items-center gap-2.5">
          <span
            class="serif-num shrink-0 rounded-full bg-white/12 px-2.5 py-0.5 text-[12px] font-bold text-[#F3EAD8]"
          >
            {{ lightbox.currentIndex + 1 }} / {{ lightbox.entries.length }}
          </span>
          <span
            v-if="lightbox.title"
            class="shrink-0 text-[12.5px] font-semibold text-[#C8BFA9]"
          >
            {{ lightbox.title }}
          </span>
          <span class="truncate text-[14px] font-bold text-[#FCF9F2]">
            {{ lightbox.currentEntry.asset.filename }}
          </span>
          <span
            v-if="lightbox.currentEntry.badgeText"
            class="shrink-0 rounded-full bg-[#3A352A] px-2.5 py-0.5 text-[11px] font-semibold text-[#E8C978]"
          >
            {{ lightbox.currentEntry.badgeText }}
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-2">
          <button
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-white/18 bg-white/10 px-3 py-1 text-[12px] font-semibold text-[#FAF6EE] transition hover:bg-white/20"
            @click="toggleZoom"
          >
            {{ zoomed ? "1x 适合屏幕" : "2x 放大细节" }}
          </button>

          <button
            v-if="lightbox.canToggleSelect"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full px-3.5 py-1 text-[12px] font-bold transition"
            :class="
              lightbox.isCurrentSelected
                ? 'bg-[var(--accent-red)] text-white hover:opacity-90'
                : 'border border-white/20 bg-white/12 text-[#FAF6EE] hover:bg-white/20'
            "
            @click="lightbox.toggleCurrentSelect"
          >
            {{ lightbox.isCurrentSelected ? "待移废纸篓（点击改保留）" : "保留中（点击标待删）" }}
          </button>

          <button
            v-if="lightbox.currentEntry.asset.sourceType === 'local'"
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-white/18 bg-white/10 px-3 py-1 text-[12px] font-semibold text-[#D6E6F2] transition hover:bg-white/20"
            @click="library.revealAssetInFinder(lightbox.currentEntry.asset)"
          >
            在访达中显示
          </button>

          <button
            type="button"
            class="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-full border border-white/18 bg-white/10 text-[#FAF6EE] transition hover:bg-white/22"
            aria-label="关闭高清预览"
            @click="lightbox.close"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
        </div>
      </header>

      <!-- 中央高清原比例舞台 -->
      <div
        class="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden px-14 py-4 select-none"
        @click.self="lightbox.close"
      >
        <button
          v-if="lightbox.entries.length > 1"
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
          @click.self="lightbox.close"
        >
          <div
            v-if="!imageLoaded"
            class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 text-[#CFC7B5]"
          >
            <span class="h-6 w-6 animate-spin rounded-full border-2 border-[#E0BC64]/35 border-t-[#E0BC64]"></span>
            <span class="text-[12px] font-medium">正在加载高清预览…</span>
          </div>
          <img
            :key="lightbox.currentEntry.asset.id"
            :src="activeHdUrl"
            :alt="lightbox.currentEntry.asset.filename"
            draggable="false"
            class="max-h-full max-w-full rounded-[10px] object-contain shadow-[0_18px_48px_rgba(0,0,0,0.55)] transition"
            :class="[
              dragging ? 'duration-0' : 'duration-200 ease-out',
              imageLoaded ? 'opacity-100' : 'opacity-0'
            ]"
            :style="{
              transform: zoomed
                ? `translate(${pan.x}px, ${pan.y}px) scale(2)`
                : 'translate(0px, 0px) scale(1)'
            }"
            @load="imageLoaded = true"
            @error="imageLoaded = true"
            @click.stop="handleStageImageClick"
          />
        </div>

        <button
          v-if="lightbox.entries.length > 1"
          type="button"
          :disabled="!lightbox.hasNext"
          class="lightbox-nav-btn right-4"
          aria-label="下一张"
          @click.stop="lightbox.next"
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
        <div class="flex flex-wrap items-center justify-between gap-2 text-[12px] text-[#CFC7B5]">
          <div class="flex flex-wrap items-center gap-2">
            <span>{{ formatDateTime(lightbox.currentEntry.asset.takenAt) }}</span>
            <span v-if="formatResolution(lightbox.currentEntry.asset.width, lightbox.currentEntry.asset.height)">
              · {{ formatResolution(lightbox.currentEntry.asset.width, lightbox.currentEntry.asset.height) }}
            </span>
            <span v-if="lightbox.currentEntry.asset.duration > 0">
              · {{ formatDuration(lightbox.currentEntry.asset.duration) }}
            </span>
            <span class="serif-num">· {{ formatBytes(lightbox.currentEntry.asset.fileSize) }}</span>
            <span
              v-if="lightbox.currentEntry.asset.isCloudOnly"
              class="rounded-full bg-[#2C465E] px-2 py-0.5 text-[10.5px] font-semibold text-[#CBE3F7]"
            >
              iCloud 云端（零原图下载预览）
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

          <span class="text-[11px] text-[#9B9384]">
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
          v-if="filmstripItems.length > 1"
          class="flex items-center justify-center gap-2 overflow-x-auto pb-0.5"
        >
          <button
            v-for="item in filmstripItems"
            :key="item.entry.asset.id"
            type="button"
            class="relative h-12 w-14 shrink-0 cursor-pointer overflow-hidden rounded-[8px] border-2 transition"
            :class="
              item.index === lightbox.currentIndex
                ? 'scale-105 border-[#E0BC64] shadow-[0_0_0_2px_rgba(224,188,100,0.35)]'
                : lightbox.isAssetSelected(item.entry.asset.id)
                  ? 'border-[var(--accent-red)] opacity-85'
                  : 'border-white/15 opacity-60 hover:opacity-95'
            "
            :title="item.entry.asset.filename"
            @click="lightbox.jumpTo(item.index)"
          >
            <img
              :src="item.entry.asset.thumbUrl"
              :alt="item.entry.asset.filename"
              class="h-full w-full object-cover"
            />
          </button>
        </div>
      </footer>
    </div>
  </Teleport>
</template>

<style scoped>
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
