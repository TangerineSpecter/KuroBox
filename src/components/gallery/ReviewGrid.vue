<script setup lang="ts">
import { useVirtualizer } from "@tanstack/vue-virtual";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLightboxStore } from "@/stores/lightbox";
import { formatBytes, formatDuration } from "@/utils/format";

const emit = defineEmits<{ inspect: [index: number] }>();
const cleanup = useCleanupStore();
const lightbox = useLightboxStore();
const viewport = ref<HTMLElement>();
const columns = ref(4);
const rowHeight = 208;
const rows = computed(() => Math.ceil(cleanup.modalItems.length / columns.value));
const virtualizer = useVirtualizer(computed(() => ({
  count: rows.value,
  getScrollElement: () => viewport.value ?? null,
  estimateSize: () => rowHeight,
  overscan: 2
})));
const visibleRows = computed(() => virtualizer.value.getVirtualItems());

function resize() {
  columns.value = Math.max(1, Math.floor((viewport.value?.clientWidth ?? 0) / 220));
}
const observer = new ResizeObserver(resize);
onMounted(async () => {
  resize();
  observer.observe(viewport.value!);
  await nextTick();
  if (viewport.value) {
    virtualizer.value.scrollToIndex(Math.floor(lightbox.currentIndex / columns.value), { align: "center" });
  }
});
onBeforeUnmount(() => observer.disconnect());

watch(() => visibleRows.value.at(-1)?.index, (last) => {
  if (last != null && last >= rows.value - 2 && cleanup.modalHasMore && !cleanup.modalError) {
    cleanup.loadModalPage();
  }
});
</script>

<template>
  <div ref="viewport" class="min-h-0 flex-1 overflow-y-auto px-4 pt-3">
    <div class="relative" :style="{ height: virtualizer.getTotalSize() + 'px' }">
      <div
        v-for="row in visibleRows"
        :key="row.index"
        class="absolute top-0 grid w-full gap-3 pb-3"
        :style="{ transform: 'translateY(' + row.start + 'px)', height: rowHeight + 'px', gridTemplateColumns: 'repeat(' + columns + ', minmax(0,1fr))' }"
      >
        <button
          v-for="(asset, offset) in cleanup.modalItems.slice(row.index * columns, (row.index + 1) * columns)"
          :key="asset.id"
          class="relative flex min-h-0 cursor-zoom-in flex-col gap-1 rounded-lg border bg-black/25 p-1 hover:border-white"
          :class="row.index * columns + offset === lightbox.currentIndex ? 'border-[var(--accent-gold)]' : 'border-white/10'"
          @click="emit('inspect', row.index * columns + offset)"
        >
          <div class="relative min-h-0 w-full flex-1 overflow-hidden rounded-[6px] bg-[#23211C]/70">
            <ThumbImage :src="asset.thumbUrl" :alt="asset.filename" img-class="object-contain" />
          </div>
          <span class="flex w-full gap-2 px-1 text-xs text-[#CFC7B5]">
            <span class="flex-1 truncate text-left">{{ asset.filename }}</span>
            <span v-if="asset.duration">{{ formatDuration(asset.duration) }}</span>
            {{ formatBytes(asset.fileSize) }}
          </span>
          <span v-if="cleanup.keptIds.has(asset.id)" class="absolute top-2 right-2 rounded bg-[#34674F] px-2 py-1 text-xs">保留</span>
          <span v-else-if="cleanup.selectedIds.has(asset.id)" class="absolute top-2 right-2 rounded bg-[var(--accent-red)] px-2 py-1 text-xs">
            {{ cleanup.currentCategory === "livephotos" ? "已选" : "待删" }}
          </span>
        </button>
      </div>
    </div>
  </div>
</template>
