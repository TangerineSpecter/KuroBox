<script setup lang="ts">
import ScrollLoader from "@/components/ScrollLoader.vue";
import { computed } from "vue";
import { CATEGORY_META, useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import {
  formatBytes,
  formatDateTime,
  formatDuration,
  formatResolution
} from "@/utils/format";

const cleanup = useCleanupStore();
const library = useLibraryStore();
const lightbox = useLightboxStore();

const meta = computed(() => {
  const base = CATEGORY_META[cleanup.currentCategory] || {
    title: "专项整理",
    subtitle: "勾选需要清理的项目"
  };
  return {
    title: cleanup.customModalTitle ?? base.title,
    subtitle: cleanup.customModalSubtitle ?? base.subtitle
  };
});

const allSelected = computed(
  () =>
    cleanup.modalItems.length > 0 &&
    cleanup.selectedIds.size === cleanup.modalItems.length
);

const isLivePhotoCategory = computed(
  () => cleanup.currentCategory === "livephotos"
);

function openItemLightbox(index: number) {
  lightbox.open({
    title: meta.value.title,
    entries: cleanup.modalItems.map((asset) => ({
      asset,
      badgeText:
        asset.overallScore != null
          ? `${asset.overallScore.toFixed(1)}分${asset.aestheticScore != null ? " · Apple Vision" : ""}`
          : undefined
    })),
    startIndex: index,
    isSelected: (id) => cleanup.selectedIds.has(id),
    onToggleSelect: (id) => cleanup.toggleItemSelection(id)
  });
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="cleanup.modalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(24,22,18,0.48)] p-4 backdrop-blur-[3px]"
      role="dialog"
      aria-modal="true"
      @click.self="cleanup.closeModal"
    >
      <div
        class="flex max-h-[84vh] w-full max-w-[540px] flex-col overflow-hidden rounded-[24px] border border-[var(--card-border)] bg-[var(--bg-paper)] shadow-[0_22px_48px_rgba(20,18,14,0.28)]"
      >
        <div
          class="flex items-center justify-between border-b border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-4"
        >
          <div>
            <div class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">
              {{ meta.title }}
            </div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
              {{ meta.subtitle }}
            </div>
          </div>
          <button
            type="button"
            class="circle-btn"
            style="width: 32px; height: 32px"
            aria-label="关闭"
            @click="cleanup.closeModal"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
        </div>

        <div class="flex-1 overflow-y-auto px-5 py-4">
          <div v-if="cleanup.modalLoading && !cleanup.modalItems.length" class="py-10 text-center text-[13px] text-[var(--ink-muted)]">
            正在加载真实媒体清单…
          </div>

          <div
            v-else-if="!cleanup.modalError && cleanup.modalItems.length === 0"
            class="py-10 text-center text-[13.5px] text-[var(--ink-muted)]"
          >
            <div class="mb-2 text-[28px]">🐾</div>
            <div class="mb-1 font-bold text-[var(--ink-primary)]">这里已经很干净啦</div>
            <div>当前分类暂无待清理项目</div>
          </div>

          <div v-else class="flex flex-col gap-2.5">
            <div
              v-for="(item, idx) in cleanup.modalItems"
              :key="item.id"
              class="flex items-center gap-3 rounded-[14px] border px-3 py-2.5 transition"
              :class="
                cleanup.selectedIds.has(item.id)
                  ? 'border-[#D9A296] bg-[#F9ECE8]'
                  : 'border-[var(--card-border)] bg-[var(--card-light)]'
              "
            >
              <button
                type="button"
                class="group relative h-[48px] w-[58px] shrink-0 cursor-zoom-in overflow-hidden rounded-[10px] bg-[#23211C]"
                aria-label="放大查看此图"
                title="点击放大查看高清原图（← → 切换上下项）"
                @click.stop="openItemLightbox(idx)"
              >
                <img
                  loading="lazy"
                  :src="item.thumbUrl"
                  :alt="item.filename"
                  class="h-full w-full object-cover"
                />
                <span
                  class="absolute inset-0 flex items-center justify-center bg-black/40 text-white opacity-0 transition group-hover:opacity-100"
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
                    <circle cx="11" cy="11" r="7" />
                    <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
                  </svg>
                </span>
              </button>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <span class="truncate text-[13.5px] font-bold text-[var(--ink-primary)]">
                    {{ item.filename }}
                  </span>
                  <span
                    v-if="item.overallScore != null"
                    class="serif-num shrink-0 rounded-full px-1.5 py-0.5 text-[10.5px] font-bold"
                    :class="
                      item.overallScore >= 70
                        ? 'bg-[#FAF0EC] text-[var(--accent-red)]'
                        : 'bg-[#F3ECD8] text-[#6B5120]'
                    "
                    :title="item.aestheticScore != null ? '含 Apple Silicon Vision 美学模型评分' : '画质与元数据初评'"
                  >
                    {{ item.overallScore.toFixed(1) }}分
                  </span>
                  <span
                    v-if="item.reviewed"
                    class="shrink-0 rounded-full bg-[#ECE6D8] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-secondary)]"
                  >
                    已整理
                  </span>
                </div>
                <div class="mt-0.5 truncate text-[11.5px] text-[var(--ink-muted)]">
                  {{ formatDateTime(item.takenAt) }} ·
                  <template v-if="formatResolution(item.width, item.height)">
                    {{ formatResolution(item.width, item.height) }} ·
                  </template>
                  <template v-if="item.duration > 0">
                    {{ formatDuration(item.duration) }} ·
                  </template>
                  {{ formatBytes(item.fileSize) }}
                  <span v-if="item.isCloudOnly" class="ml-1 font-semibold text-[var(--accent-blue)]">
                    · iCloud 云端
                  </span>
                </div>
                <div class="mt-0.5 flex items-center gap-2 text-[10.5px]">
                  <button
                    v-if="item.sourceType === 'local'"
                    type="button"
                    class="cursor-pointer font-semibold text-[var(--accent-blue)] hover:underline"
                    @click="library.revealAssetInFinder(item)"
                  >
                    在访达中显示
                  </button>
                  <span v-if="item.utilityReason" class="truncate text-[var(--accent-red)]">
                    {{ item.utilityReason }}
                  </span>
                </div>
              </div>
              <button
                type="button"
                class="shrink-0 cursor-pointer rounded-full border px-3 py-1 text-[12px] font-semibold transition"
                :class="
                  cleanup.selectedIds.has(item.id)
                    ? 'border-[var(--accent-red)] bg-[var(--accent-red)] text-[#FFFDF8]'
                    : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-primary)] hover:bg-[#EFE8D8]'
                "
                @click="cleanup.toggleItemSelection(item.id)"
              >
                {{ cleanup.selectedIds.has(item.id) ? "待删" : "保留" }}
              </button>
            </div>
          </div>
          <button
            v-if="cleanup.modalError"
            class="w-full py-3 text-[13px] text-[var(--accent-red)]"
            @click="cleanup.loadModalPage"
          >加载失败，点击重试</button>
          <ScrollLoader
            v-else-if="cleanup.modalHasMore"
            :key="cleanup.modalItems.length"
            @load="cleanup.loadModalPage"
          />
        </div>

        <div
          v-if="cleanup.modalItems.length > 0"
          class="flex flex-col gap-2 border-t border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-3.5"
        >
          <div v-if="cleanup.modalHasMore" class="text-[12px] text-[var(--ink-muted)]">
            已加载 {{ cleanup.modalItems.length }} / {{ cleanup.modalTotal }} 项 · 全选和保留仅作用于已加载项
          </div>
          <div
            v-if="cleanup.selectedCloudBytes > 0"
            class="rounded-[10px] bg-[#EEF3F7] px-3 py-1.5 text-[11.5px] text-[var(--accent-blue)]"
          >
            预计释放本地 {{ formatBytes(cleanup.selectedLocalBytes) }} · iCloud 云端
            {{ formatBytes(cleanup.selectedCloudBytes) }}（移入“最近删除”后清空立即到账）
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2.5">
            <span class="text-[12.5px] text-[var(--ink-muted)]">
              <template v-if="cleanup.selectedItems.length > 0">
                已选 {{ cleanup.selectedItems.length }} 项 ·
                <strong class="serif-num text-[var(--accent-red)]">
                  {{ formatBytes(cleanup.selectedTotalBytes) }}
                </strong>
              </template>
              <template v-else><span v-if="!cleanup.modalHasMore">共 {{ cleanup.modalTotal }} 项 · </span>已选 0 项</template>
            </span>

            <div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                class="cursor-pointer rounded-[12px] border border-[var(--card-border)] bg-transparent px-3 py-2 text-[12.5px] font-semibold text-[var(--ink-secondary)] hover:bg-[#F4EFE2]"
                @click="cleanup.toggleSelectAll"
              >
                {{ allSelected ? "取消全选" : "全选" }}
              </button>

              <button
                v-if="cleanup.unselectedItems.length > 0"
                type="button"
                class="cursor-pointer rounded-[12px] border border-[#D8CEB8] bg-[#FAF6EC] px-3 py-2 text-[12.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
                @click="cleanup.markUnselectedAsReviewed"
              >
                保留标已整理
              </button>

              <button
                v-if="isLivePhotoCategory"
                type="button"
                :disabled="cleanup.selectedItems.length === 0"
                class="cursor-pointer rounded-[12px] bg-[var(--accent-blue)] px-3.5 py-2 text-[12.5px] font-bold text-white transition hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
                @click="cleanup.slimSelectedLivePhotos"
              >
                转静态瘦身
              </button>

              <button
                type="button"
                :disabled="cleanup.selectedItems.length === 0"
                class="cursor-pointer rounded-[12px] bg-[var(--card-dark)] px-4 py-2 text-[13px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45"
                @click="cleanup.confirmModalCleanup"
              >
                移入废纸篓
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
