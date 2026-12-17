<script setup lang="ts">
import { useVirtualizer } from "@tanstack/vue-virtual";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes, formatDateTime, formatDuration } from "@/utils/format";

const props = defineProps<{
  items: MediaAssetDto[];
  selectedIds: Set<number>;
  columnWidth?: number;
}>();

const emit = defineEmits<{
  toggle: [asset: MediaAssetDto];
}>();

const library = useLibraryStore();
const lightbox = useLightboxStore();
const scrollContainerRef = ref<HTMLElement | null>(null);
const containerWidth = ref(860);

const cols = computed(() => {
  const minW = props.columnWidth ?? 186;
  return Math.max(2, Math.floor(containerWidth.value / minW));
});

const rowCount = computed(() => Math.ceil(props.items.length / cols.value));

const rowVirtualizer = useVirtualizer(
  computed(() => ({
    count: rowCount.value,
    getScrollElement: () => scrollContainerRef.value,
    estimateSize: () => 204,
    overscan: 3
  }))
);

let resizeObserver: ResizeObserver | null = null;

onMounted(() => {
  if (scrollContainerRef.value) {
    containerWidth.value = scrollContainerRef.value.clientWidth || 860;
    resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        if (entry.contentRect.width > 0) {
          containerWidth.value = entry.contentRect.width;
        }
      }
    });
    resizeObserver.observe(scrollContainerRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
});

function rowItems(rowIndex: number): MediaAssetDto[] {
  const start = rowIndex * cols.value;
  return props.items.slice(start, start + cols.value);
}

function openGalleryLightbox(item: MediaAssetDto) {
  const idx = props.items.findIndex((i) => i.id === item.id);
  lightbox.open({
    title: "虚拟滚动画廊",
    entries: props.items.map((asset) => ({ asset })),
    startIndex: idx >= 0 ? idx : 0,
    isSelected: (id) => props.selectedIds.has(id),
    onToggleSelect: (id) => {
      const target = props.items.find((i) => i.id === id);
      if (target) emit("toggle", target);
    }
  });
}
</script>

<template>
  <div
    ref="scrollContainerRef"
    class="h-[440px] w-full overflow-y-auto rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-3"
  >
    <div v-if="items.length === 0" class="flex h-full flex-col items-center justify-center gap-2 text-[var(--ink-muted)]">
      <div class="text-[28px]">🐾</div>
      <div class="text-[14px] font-bold text-[var(--ink-primary)]">当前筛选条件下暂无媒体项</div>
      <div class="text-[12px]">点击顶部「导入照片源」扫描本地文件夹或系统照片库</div>
    </div>

    <div
      v-else
      class="relative w-full"
      :style="{ height: `${rowVirtualizer.getTotalSize()}px` }"
    >
      <div
        v-for="virtualRow in rowVirtualizer.getVirtualItems()"
        :key="virtualRow.index"
        class="absolute top-0 left-0 grid w-full gap-3 pb-3"
        :style="{
          transform: `translateY(${virtualRow.start}px)`,
          gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`
        }"
      >
        <div
          v-for="item in rowItems(virtualRow.index)"
          :key="item.id"
          role="button"
          tabindex="0"
          class="group relative flex cursor-pointer flex-col overflow-hidden rounded-[14px] border text-left transition"
          :class="
            selectedIds.has(item.id)
              ? 'border-[var(--accent-red)] bg-[#F9ECE8] ring-2 ring-[var(--accent-red)]/30'
              : 'border-[var(--card-border)] bg-[#FAF6EC] hover:border-[#CFC3AA]'
          "
          @click="emit('toggle', item)"
          @keydown.enter="emit('toggle', item)"
        >
          <div class="relative h-[126px] w-full overflow-hidden bg-[#23211C]">
            <img
              :src="item.thumbUrl"
              :alt="item.filename"
              loading="lazy"
              decoding="async"
              class="h-full w-full object-cover transition duration-200 group-hover:scale-[1.03]"
            />

            <span
              v-if="item.mediaType === 'video'"
              class="absolute bottom-1.5 left-1.5 rounded-full bg-black/65 px-2 py-0.5 text-[10.5px] font-semibold text-[#FAF6EE]"
            >
              视频 {{ formatDuration(item.duration) }}
            </span>
            <span
              v-if="item.isCloudOnly"
              class="absolute top-1.5 left-1.5 rounded-full bg-[#3C5D7A]/90 px-2 py-0.5 text-[10px] font-semibold text-white"
            >
              iCloud
            </span>
            <span
              class="absolute top-1.5 right-1.5 rounded-full px-2 py-0.5 text-[10.5px] font-bold"
              :class="
                selectedIds.has(item.id)
                  ? 'bg-[var(--accent-red)] text-white'
                  : 'bg-black/45 text-[#FAF6EE]'
              "
            >
              {{ selectedIds.has(item.id) ? "待删" : formatBytes(item.fileSize) }}
            </span>

            <button
              type="button"
              class="absolute right-1.5 bottom-1.5 flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-black/62 text-[#FAF6EE] opacity-0 backdrop-blur-[2px] transition group-hover:opacity-100 hover:bg-black/85"
              aria-label="放大查看此图"
              title="放大查看原比例大图"
              @click.stop="openGalleryLightbox(item)"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
                <circle cx="11" cy="11" r="7" />
                <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
              </svg>
            </button>
          </div>

          <div class="flex flex-col gap-0.5 px-2.5 py-2">
            <div class="truncate text-[12px] font-bold text-[var(--ink-primary)]">
              {{ item.filename }}
            </div>
            <div class="flex items-center justify-between gap-1 text-[10.5px] text-[var(--ink-muted)]">
              <span class="truncate">{{ formatDateTime(item.takenAt) }}</span>
              <button
                v-if="item.sourceType === 'local'"
                type="button"
                class="shrink-0 cursor-pointer font-semibold text-[var(--accent-blue)] opacity-0 transition group-hover:opacity-100 hover:underline"
                @click.stop="library.revealAssetInFinder(item)"
              >
                定位
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
    <slot />
  </div>
</template>
