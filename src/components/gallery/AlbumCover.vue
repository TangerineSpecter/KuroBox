<script setup lang="ts">
import { ref, watch } from "vue";
import { useLibraryStore } from "@/stores/library";
import type { CategoryKey } from "@/types/media";

const props = defineProps<{ category?: CategoryKey; count: number; coverUrls?: string[] }>();
const library = useLibraryStore();
const candidates = ref<string[]>([]);
const ready = ref(false);

watch(
  () => [props.category ? library.overview : props.coverUrls, props.category, props.count],
  async (_, __, onCleanup) => {
    let cancelled = false;
    onCleanup(() => { cancelled = true; });
    candidates.value = [];
    ready.value = false;
    if (!props.count) return;

    let urls = props.coverUrls ?? [];
    if (props.category) {
      const page = library.createAssetPager(props.category);
      const result = await page(0, 4).catch(() => null);
      if (cancelled || !result) return;
      urls = result.items.map(item => item.thumbUrl);
    }

    // 严格预览只读取本地缩略图，失败时跳过后端的占位图。
    candidates.value = urls.map(thumbUrl =>
      thumbUrl.startsWith("data:") ? thumbUrl
        : thumbUrl + (thumbUrl.includes("?") ? "&" : "?") + "preview=1"
    );
  },
  { immediate: true }
);
</script>

<template>
  <div class="album-thumb" :class="{ compact: !category }">
    <img
      v-if="candidates.length"
      :loading="category ? 'eager' : 'lazy'"
      :class="{ 'opacity-0': !ready }"
      :key="candidates[0]"
      :src="candidates[0]"
      alt=""
      class="absolute inset-0 h-full w-full object-cover transition-opacity duration-300 ease-out"
      @load="ready = true"
      @error="ready = false; candidates.shift()"
    />
    <slot v-if="!ready" />
  </div>
</template>

<style scoped>
.album-thumb {
  position: relative;
  height: 108px;
  border-radius: 12px;
  margin-bottom: 9px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}

.album-thumb.compact {
  flex: 0 0 42px;
  height: 42px;
  margin: 0;
  border-radius: 8px;
  background: var(--card-border);
  color: var(--ink-muted);
}
</style>
