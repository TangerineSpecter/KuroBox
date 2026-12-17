<script setup lang="ts">
import { computed, ref } from "vue";
import SimilarGroupCard from "@/components/gallery/SimilarGroupCard.vue";
import UtilityCleanupView from "@/components/gallery/UtilityCleanupView.vue";
import VirtualGallery from "@/components/gallery/VirtualGallery.vue";
import { useLibraryStore } from "@/stores/library";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();

type SmartTab = "groups" | "utility" | "gallery";
const activeTab = ref<SmartTab>("groups");
const gallerySelectedIds = ref<Set<number>>(new Set());

const gallerySelectedItems = computed(() =>
  library.galleryAssets.filter((a) => gallerySelectedIds.value.has(a.id))
);

const gallerySelectedBytes = computed(() =>
  gallerySelectedItems.value.reduce((acc, a) => acc + a.fileSize, 0)
);

function toggleGalleryAsset(asset: MediaAssetDto) {
  const next = new Set(gallerySelectedIds.value);
  if (next.has(asset.id)) next.delete(asset.id);
  else next.add(asset.id);
  gallerySelectedIds.value = next;
}

async function handleCleanGroup(targets: MediaAssetDto[], groupType: string) {
  await library.cleanAssets(targets, groupType === "exact" ? "duplicates" : "similar");
}

async function handleCleanUtility(targets: MediaAssetDto[], category: string) {
  await library.cleanAssets(targets, category);
}

async function handleCleanGallerySelected() {
  if (gallerySelectedItems.value.length === 0) return;
  await library.cleanAssets(gallerySelectedItems.value, "all");
  gallerySelectedIds.value = new Set();
}
</script>

<template>
  <div class="flex flex-col gap-3.5">
    <!-- 子视图切换分段栏 -->
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="inline-flex rounded-full border border-[var(--card-border)] bg-[var(--card-light)] p-1">
        <button
          type="button"
          class="cursor-pointer rounded-full px-4 py-1.5 text-[12.5px] font-bold transition"
          :class="
            activeTab === 'groups'
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
          "
          @click="activeTab = 'groups'"
        >
          重复与相似组 ({{ library.assetGroups.length }})
        </button>
        <button
          type="button"
          class="cursor-pointer rounded-full px-4 py-1.5 text-[12.5px] font-bold transition"
          :class="
            activeTab === 'utility'
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
          "
          @click="activeTab = 'utility'"
        >
          低价值废片审查 ({{ library.utilityAssets.length }})
        </button>
        <button
          type="button"
          class="cursor-pointer rounded-full px-4 py-1.5 text-[12.5px] font-bold transition"
          :class="
            activeTab === 'gallery'
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
          "
          @click="activeTab = 'gallery'"
        >
          虚拟滚动画廊 ({{ library.galleryAssets.length }})
        </button>
      </div>

      <button
        v-if="activeTab === 'gallery' && gallerySelectedItems.length > 0"
        type="button"
        class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-1.5 text-[12.5px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
        @click="handleCleanGallerySelected"
      >
        清理已选 {{ gallerySelectedItems.length }} 项（释放 {{ formatBytes(gallerySelectedBytes) }}）
      </button>
    </div>

    <!-- Tab 1: 相似与完全重复组对比 -->
    <div v-if="activeTab === 'groups'" class="flex flex-col gap-3.5">
      <div
        v-if="library.assetGroups.length === 0"
        class="flex flex-col items-center justify-center gap-2 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] py-14 text-[var(--ink-muted)]"
      >
        <div class="text-[32px]">🐾</div>
        <div class="text-[15px] font-bold text-[var(--ink-primary)]">暂未发现重复或相似组</div>
        <div class="text-[12px]">点击右上角「导入照片源」扫描本地目录，流水线将自动聚类并推荐最佳照片</div>
      </div>

      <SimilarGroupCard
        v-for="group in library.assetGroups"
        :key="group.groupId"
        :group="group"
        @clean="handleCleanGroup"
      />
    </div>

    <!-- Tab 2: 废片分类审查 -->
    <UtilityCleanupView
      v-else-if="activeTab === 'utility'"
      :items="library.utilityAssets"
      @clean="handleCleanUtility"
    />

    <!-- Tab 3: @tanstack/vue-virtual 十万级虚拟画廊 -->
    <div v-else class="flex flex-col gap-2">
      <div class="flex items-center justify-between text-[12px] text-[var(--ink-muted)]">
        <span>由 @tanstack/vue-virtual 驱动 · 缩略图经 Tauri thumb:// 异步流按需加载，点击卡片勾选待删</span>
        <span v-if="gallerySelectedItems.length > 0" class="font-bold text-[var(--accent-red)]">
          已选 {{ gallerySelectedItems.length }} 项 · {{ formatBytes(gallerySelectedBytes) }}
        </span>
      </div>
      <VirtualGallery
        :items="library.galleryAssets"
        :selected-ids="gallerySelectedIds"
        @toggle="toggleGalleryAsset"
      />
    </div>
  </div>
</template>
