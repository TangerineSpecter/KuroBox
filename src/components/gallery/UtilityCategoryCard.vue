<script lang="ts">
import type { MediaAssetDto } from "@/types/media";

export interface UtilityCardGroup {
  key: string;
  title: string;
  desc: string;
  badgeColor: string;
  items: MediaAssetDto[];
}
</script>

<script setup lang="ts">
import { useVirtualizer, type VirtualItem } from "@tanstack/vue-virtual";
import { computed, ref } from "vue";
import { useSettingsStore } from "@/stores/settings";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useLibraryStore } from "@/stores/library";
import { formatBytes } from "@/utils/format";

const settingsStore = useSettingsStore();

const props = defineProps<{
  group: UtilityCardGroup;
  selectedIds: Set<number>;
  selectedCount: number;
}>();

const emit = defineEmits<{
  toggle: [id: number];
  selectAll: [];
  clearSelection: [];
  openLightbox: [index: number];
}>();

const library = useLibraryStore();
const scrollRef = ref<HTMLElement | null>(null);

const virtualizer = useVirtualizer(
  computed(() => ({
    count: props.group.items.length,
    getScrollElement: () => scrollRef.value,
    estimateSize: (index: number) => {
      const item = props.group.items[index];
      const hasMetaRow = Boolean(item?.ocrSummary) || item?.sourceType === "local";
      return hasMetaRow ? 92 : 76;
    },
    overscan: 2
  }))
);

const virtualRows = computed(() => {
  const rows: Array<{ row: VirtualItem; item: MediaAssetDto }> = [];
  for (const row of virtualizer.value.getVirtualItems()) {
    const item = props.group.items[row.index];
    if (item) rows.push({ row, item });
  }
  return rows;
});

function measureRow(el: unknown) {
  if (el instanceof Element) {
    virtualizer.value.measureElement(el);
  }
}
</script>

<template>
  <section class="flex h-full min-h-[320px] w-[388px] shrink-0 flex-col gap-2.5 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
    <div class="flex shrink-0 items-start justify-between gap-2">
      <div>
        <div class="flex items-center gap-2">
          <span
            class="h-2.5 w-2.5 rounded-full"
            :style="{ backgroundColor: group.badgeColor }"
          ></span>
          <h3 class="text-[14.5px] font-extrabold text-[var(--ink-primary)]">
            {{ group.title }}
          </h3>
          <span class="serif-num rounded-full bg-black/[0.06] px-2 py-0.5 text-[11px] font-bold text-[var(--ink-secondary)]">
            {{ group.items.length }}
          </span>
        </div>
        <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">{{ group.desc }}</p>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <button
          v-if="selectedCount < group.items.length"
          type="button"
          class="cursor-pointer rounded-full border border-[#D8CEB8] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)] transition hover:border-[#BEB095] hover:bg-[#EFE7D5] hover:text-[var(--ink-primary)]"
          @click="emit('selectAll')"
        >
          全选
        </button>
        <button
          v-if="selectedCount > 0"
          type="button"
          class="cursor-pointer rounded-full border border-[#D9A296] bg-[#F9ECE8] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-red)] transition hover:bg-[#F3DCD5]"
          @click="emit('clearSelection')"
        >
          清空勾选
        </button>
      </div>
    </div>

    <div ref="scrollRef" class="min-h-0 flex-1 overflow-y-auto pr-1">
      <div
        class="relative w-full"
        :style="{ height: `${virtualizer.getTotalSize()}px` }"
      >
        <div
          v-for="entry in virtualRows"
          :key="entry.item.id"
          :ref="measureRow"
          :data-index="entry.row.index"
          class="absolute top-0 left-0 w-full"
          :class="entry.row.index < group.items.length - 1 ? 'pb-2' : ''"
          :style="{ transform: `translateY(${entry.row.start}px)` }"
        >
          <div
            class="flex cursor-pointer items-center gap-3 rounded-[13px] border p-2.5 transition"
            :class="
              selectedIds.has(entry.item.id)
                ? 'border-[#D9A296] bg-[#F9ECE8]'
                : 'border-[var(--card-border)] bg-[#FAF6EC] hover:bg-[#F3ECDC]'
            "
            @click="emit('toggle', entry.item.id)"
          >
            <button
              type="button"
              class="group relative h-[46px] w-[56px] shrink-0 cursor-zoom-in overflow-hidden rounded-[9px] bg-[#23211C]"
              aria-label="放大查看此图"
              title="放大查看原比例大图（← → 切换同组废片）"
              @click.stop="emit('openLightbox', entry.row.index)"
            >
              <ThumbImage
                :src="entry.item.thumbUrl"
                :alt="entry.item.filename"
                img-class="object-cover"
                compact
              />
              <span
                class="absolute inset-0 flex items-center justify-center bg-black/40 text-white opacity-0 transition group-hover:opacity-100"
              >
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
                  <circle cx="11" cy="11" r="7" />
                  <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
                </svg>
              </span>
            </button>

            <div class="min-w-0 flex-1">
              <div class="truncate text-[12.5px] font-bold text-[var(--ink-primary)]">
                {{ entry.item.filename }}
              </div>
              <div class="truncate text-[11px] text-[var(--ink-muted)]">
                {{ entry.item.utilityReason || "规则命中" }} · {{ formatBytes(entry.item.fileSize) }}
              </div>
              <div v-if="entry.item.ocrSummary || entry.item.sourceType === 'local'" class="mt-0.5 flex items-center gap-2">
                <span
                  v-if="entry.item.ocrSummary"
                  class="truncate text-[10.5px] font-medium text-[var(--accent-blue)]"
                >
                  OCR：{{ entry.item.ocrSummary }}
                </span>
                <button
                  v-if="entry.item.sourceType === 'local'"
                  type="button"
                  class="shrink-0 cursor-pointer text-[10.5px] font-semibold text-[var(--accent-blue)] hover:underline"
                  @click.stop="library.revealAssetInFinder(entry.item)"
                >
                  {{ settingsStore.fileManagerName }}定位
                </button>
              </div>
            </div>

            <span
              class="shrink-0 rounded-full px-2.5 py-1 text-[11px] font-bold"
              :class="
                selectedIds.has(entry.item.id)
                  ? 'bg-[var(--accent-red)] text-white'
                  : 'border border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-secondary)]'
              "
            >
              {{ selectedIds.has(entry.item.id) ? "待删" : "保留" }}
            </span>
          </div>
        </div>
      </div>
    </div>

    <div
      class="flex shrink-0 items-center justify-between border-t border-[var(--card-border)]/70 pt-2 text-[11px] text-[var(--ink-muted)]"
    >
      <span>共 {{ group.items.length }} 项 · 已选 {{ selectedCount }} 项</span>
      <span>{{ group.items.length > 5 ? "向下滚动查看更多" : "已显示全部" }}</span>
    </div>
  </section>
</template>
