<script setup lang="ts">
import { computed, watch } from "vue";
import { CATEGORY_META, useCleanupStore } from "@/stores/cleanup";
import { useLightboxStore } from "@/stores/lightbox";

const cleanup = useCleanupStore();
const lightbox = useLightboxStore();
const title = computed(() => cleanup.customModalTitle ?? CATEGORY_META[cleanup.currentCategory].title);

// 同一批次只追加新页，避免重新打开预览时丢失当前位置、缩放和标记。
watch(() => cleanup.modalItems.length, (count, previous) => {
  if (!count) {
    if (previous) lightbox.close();
    return;
  }
  const entries = cleanup.modalItems.slice(previous).map((asset) => ({
    asset,
    badgeText: asset.overallScore == null ? undefined :
      `${asset.overallScore.toFixed(1)}分${asset.aestheticScore != null ? " · Apple Vision" : ""}`
  }));
  if (previous) {
    lightbox.entries.push(...entries);
    return;
  }
  lightbox.open({
    title: title.value,
    entries,
    startIndex: 0,
    isSelected: (id) => cleanup.selectedIds.has(id)
  });
});

watch(() => lightbox.isOpen, (open) => {
  if (!open && cleanup.reviewActive) cleanup.closeModal();
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="cleanup.modalOpen && !cleanup.reviewActive"
      class="fixed inset-0 z-50 flex flex-col items-center justify-center gap-4 bg-[var(--card-dark)] text-[var(--ink-on-dark)]"
      role="dialog"
      aria-modal="true"
      :aria-label="title"
    >
      <h2 class="font-bold">{{ title }}</h2>
      <p class="text-sm text-[#CFC7B5]" role="status">
        {{ cleanup.modalLoading ? "正在加载媒体…" : cleanup.modalError ? "读取失败" : "当前分类暂无待整理项目" }}
      </p>
      <div class="flex gap-4 text-sm">
        <button v-if="cleanup.modalError" class="cursor-pointer text-[var(--accent-gold)]" @click="cleanup.loadModalPage">重新加载</button>
        <button class="cursor-pointer" @click="cleanup.closeModal">返回</button>
      </div>
    </div>
  </Teleport>
</template>
