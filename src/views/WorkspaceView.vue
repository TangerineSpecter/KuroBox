<script setup lang="ts">
import { computed, ref } from "vue";
import PlushCatBox from "@/components/mascot/PlushCatBox.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { CategoryKey } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();

const catCardHovered = ref(false);

const isEmptyRealLibrary = computed(
  () => !library.isDemoMode && library.overview.totalCount === 0
);

const maxYearCount = computed(() =>
  Math.max(
    1,
    ...library.overview.insights.yearlyDistribution.map((y) => y.count)
  )
);

function openCat(category: CategoryKey) {
  cleanup.openCategoryModal(category);
}

function yearBarHeight(count: number): string {
  const px = Math.max(6, Math.round((count / maxYearCount.value) * 36));
  return `${px}px`;
}
</script>

<template>
  <div class="flex flex-col gap-3.5">
    <!-- Row 1: Hero Overview + 2 Accent Cards -->
    <div class="grid grid-cols-[1.58fr_1fr] items-stretch gap-3.5">
      <!-- 照片库概览 + 黑猫纸箱 -->
      <div
        role="button"
        tabindex="0"
        class="cat-card-host relative flex min-h-[186px] cursor-pointer flex-col justify-between overflow-hidden rounded-[20px] border border-[var(--card-border)] bg-[var(--card-light)] px-5 py-4 transition hover:-translate-y-[1px] hover:border-[#D2C5AC] hover:shadow-[0_8px_22px_rgba(45,38,26,0.07)]"
        :class="{ 'cat-happy': library.catHappy }"
        @mouseenter="catCardHovered = true"
        @mouseleave="catCardHovered = false"
        @click="
          isEmptyRealLibrary
            ? settingsStore.openScanSourceModal()
            : library.setActiveView('analytics')
        "
        @keydown.enter="
          isEmptyRealLibrary
            ? settingsStore.openScanSourceModal()
            : library.setActiveView('analytics')
        "
      >
        <div class="relative z-[2] max-w-[66%]">
          <div class="mb-1.5 flex items-center gap-2.5">
            <span class="text-[12.5px] font-medium text-[var(--ink-muted)]">照片库概览</span>
            <span
              class="inline-flex h-6 w-6 items-center justify-center rounded-full border border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-primary)]"
              aria-hidden="true"
            >
              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">
                <path d="M9 6l6 6-6 6" />
              </svg>
            </span>
          </div>

          <template v-if="isEmptyRealLibrary">
            <div class="mb-2 text-[22px] leading-[1.2] font-extrabold text-[var(--ink-primary)]">
              尚未索引任何照片库
            </div>
            <p class="mb-3.5 text-[12.5px] leading-[1.5] text-[var(--ink-muted)]">
              {{ settingsStore.supportsSystemPhotos
                ? "100% 本地离线分析 · 支持 HEIC / RAW / 视频去重，扫描系统相册不下载 iCloud 原图"
                : "100% 本地离线分析 · 支持图片 / 视频去重与自然语言搜图，全程不上传照片" }}
            </p>
            <div class="flex flex-wrap items-center gap-2">
              <button
                type="button"
                class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--accent-red)]"
                @click.stop="library.pickAndScanLocalDirectory()"
              >
                + 选择本地文件夹
              </button>
              <button
                v-if="settingsStore.supportsSystemPhotos"
                type="button"
                class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8]"
                @click.stop="library.startPhotoKitLibraryScan()"
              >
                连接系统照片库
              </button>
            </div>
          </template>

          <template v-else>
            <div class="mb-3 flex items-baseline gap-3">
              <span class="serif-num text-[38px] leading-[1.05] text-[var(--ink-primary)]">
                {{ formatBytes(library.overview.totalBytes) }}
              </span>
              <span class="text-[13px] text-[var(--ink-muted)]">
                共 {{ library.overview.totalCount }} 项
              </span>
            </div>

            <div class="mb-2.5 flex h-[8px] max-w-[300px] overflow-hidden rounded-full bg-[#E8E0CE]">
              <div
                class="h-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                :style="{ width: `${library.photoPercent}%` }"
              ></div>
              <div
                class="h-full bg-[var(--accent-red)] transition-all duration-300"
                :style="{ width: `${library.videoPercent}%` }"
              ></div>
            </div>

            <div class="flex flex-wrap items-center gap-4 text-[12px] text-[var(--ink-secondary)]">
              <span class="inline-flex items-center gap-1.5">
                <i class="h-2 w-2 rounded-full bg-[var(--accent-gold-bar)]"></i>
                照片 {{ formatBytes(library.overview.photosBytes) }} · {{ library.overview.photosCount }} 项
              </span>
              <span class="inline-flex items-center gap-1.5">
                <i class="h-2 w-2 rounded-full bg-[var(--accent-red)]"></i>
                视频 {{ formatBytes(library.overview.videosBytes) }} · {{ library.overview.videosCount }} 项
              </span>
            </div>
          </template>
        </div>

        <PlushCatBox :happy="library.catHappy" :hovered="catCardHovered" />
      </div>

      <!-- Right 2 Accent Cards -->
      <div class="flex flex-col gap-3">
        <button
          type="button"
          class="flex min-h-[87px] flex-1 cursor-pointer items-center justify-between gap-3 rounded-[20px] bg-[var(--accent-red)] px-4 py-3 text-left text-[#FAF6EE] transition hover:-translate-y-[1px] hover:shadow-[0_6px_14px_rgba(45,38,26,0.14)]"
          @click="openCat('random')"
        >
          <div>
            <div class="text-[15.5px] leading-[1.25] font-bold">随机整理</div>
            <div class="mt-1 flex items-baseline gap-1 text-[12.5px] opacity-95">
              <span>待整理</span>
              <span class="serif-num text-[19px] leading-none">
                {{ Math.min(10, library.overview.unreviewedTotal) }}
              </span>
              <span>/ {{ library.overview.unreviewedTotal }} 项</span>
            </div>
            <div class="mt-1 text-[11.5px] opacity-85">随机抽取快速筛选 ›</div>
          </div>
          <svg width="46" height="46" viewBox="0 0 52 52" fill="none" aria-hidden="true" class="shrink-0">
            <g transform="translate(24, 24)">
              <path d="M0,0 L-18,0 A18,18 0 0,1 0,-18 Z" fill="#C45C45" />
              <path d="M0,0 L0,-18 A18,18 0 0,1 18,0 Z" fill="#E0BC64" />
              <path d="M0,0 L0,18 A18,18 0 0,1 -18,0 Z" fill="#47423B" />
              <path d="M0,0 L18,0 A18,18 0 0,1 0,18 Z" fill="#3B6284" />
              <path d="M5 22 C15 21 22 14 22 5" stroke="#FAF6EE" stroke-width="2.2" stroke-linecap="round" />
              <path d="M18.5 8.5 L22 4.5 L25 9" stroke="#FAF6EE" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" />
            </g>
          </svg>
        </button>

        <button
          type="button"
          class="flex min-h-[87px] flex-1 cursor-pointer items-center justify-between gap-3 rounded-[20px] bg-[var(--accent-gold)] px-4 py-3 text-left text-[var(--ink-primary)] transition hover:-translate-y-[1px] hover:shadow-[0_6px_14px_rgba(45,38,26,0.12)]"
          @click="openCat('onthisday')"
        >
          <div>
            <div class="text-[15.5px] leading-[1.25] font-bold">往年今日</div>
            <div class="mt-1 flex items-baseline gap-1 text-[12.5px] opacity-95">
              <span class="serif-num text-[19px] leading-none">{{ library.overview.onThisDayCount }}</span>
              <span>项</span>
            </div>
            <div class="mt-1 text-[11.5px] opacity-80">回顾历年今天 ›</div>
          </div>
          <svg width="44" height="44" viewBox="0 0 50 50" fill="none" aria-hidden="true" class="shrink-0">
            <rect x="6" y="10" width="38" height="33" rx="6" fill="#FAF6EE" stroke="#1E1D19" stroke-width="2.4" />
            <path d="M6 17 C6 13.5 8.5 10 12 10 L38 10 C41.5 10 44 13.5 44 17 L44 20 L6 20 Z" fill="#D8B35A" stroke="#1E1D19" stroke-width="2.4" />
            <rect x="14" y="6" width="4.2" height="8" rx="2" fill="#1E1D19" />
            <rect x="31.8" y="6" width="4.2" height="8" rx="2" fill="#1E1D19" />
            <circle cx="14.5" cy="26.5" r="1.7" fill="#1E1D19" />
            <circle cx="21.5" cy="26.5" r="1.7" fill="#1E1D19" />
            <circle cx="28.5" cy="26.5" r="1.7" fill="#1E1D19" />
            <circle cx="35.5" cy="26.5" r="1.7" fill="#1E1D19" />
            <circle cx="14.5" cy="33" r="1.7" fill="#1E1D19" />
            <circle cx="21.5" cy="33" r="1.7" fill="#1E1D19" />
            <circle cx="28.5" cy="33" r="1.7" fill="#1E1D19" />
            <path d="M35 43 L44 34 L44 37 C44 40.3 41.3 43 38 43 Z" fill="#B64B3A" />
          </svg>
        </button>
      </div>
    </div>

    <!-- Row 2: 3-Column Dark Time Buckets -->
    <div class="grid grid-cols-3 gap-3">
      <button type="button" class="desk-bucket-card" @click="openCat('week')">
        <div class="flex items-center">
          <div class="mr-3 flex h-[38px] w-[38px] shrink-0 items-center justify-center">
            <svg width="32" height="32" viewBox="0 0 38 38" fill="none">
              <rect x="6" y="7" width="25" height="25" rx="4.5" transform="rotate(3 18 19)" fill="#EFE6D0" stroke="#36332D" stroke-width="1.2" />
              <path d="M23 7 L31 7 L31 15 Z" fill="#C4533C" />
              <rect x="11" y="15" width="14" height="2.2" rx="1.1" fill="#C5B99E" />
              <rect x="11" y="20" width="10" height="2.2" rx="1.1" fill="#C5B99E" />
            </svg>
          </div>
          <div>
            <div class="text-[15.5px] font-bold text-[var(--ink-on-dark)]">本周新增</div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-on-dark-muted)]">
              共 {{ library.overview.weekBucket.total }} 项
            </div>
          </div>
        </div>
        <div class="text-right">
          <span class="serif-num block text-[22px] leading-[1.05] text-[var(--ink-on-dark)]">
            {{ library.overview.weekBucket.pending }}
          </span>
          <span class="mt-0.5 block text-[11px] text-[var(--ink-on-dark-muted)]">未整理</span>
        </div>
      </button>

      <button type="button" class="desk-bucket-card" @click="openCat('month')">
        <div class="flex items-center">
          <div class="mr-3 flex h-[38px] w-[38px] shrink-0 items-center justify-center">
            <svg width="32" height="32" viewBox="0 0 38 38" fill="none">
              <rect x="6" y="8" width="26" height="24" rx="4.5" fill="#F2EAD5" />
              <path d="M6 12.5 C6 10 8 8 10.5 8 L27.5 8 C30 8 32 10 32 12.5 L32 15 L6 15 Z" fill="#D8B362" />
              <path d="M25 32 L32 25 L32 28 C32 30.2 30.2 32 28 32 Z" fill="#C4533C" />
            </svg>
          </div>
          <div>
            <div class="text-[15.5px] font-bold text-[var(--ink-on-dark)]">本月新增</div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-on-dark-muted)]">
              共 {{ library.overview.monthBucket.total }} 项
            </div>
          </div>
        </div>
        <div class="text-right">
          <span class="serif-num block text-[22px] leading-[1.05] text-[var(--ink-on-dark)]">
            {{ library.overview.monthBucket.pending }}
          </span>
          <span class="mt-0.5 block text-[11px] text-[var(--ink-on-dark-muted)]">未整理</span>
        </div>
      </button>

      <button type="button" class="desk-bucket-card" @click="openCat('year')">
        <div class="flex items-center">
          <div class="mr-3 flex h-[38px] w-[38px] shrink-0 items-center justify-center">
            <svg width="32" height="32" viewBox="0 0 38 38" fill="none">
              <rect x="9" y="8" width="16" height="14" rx="2" transform="rotate(-7 17 15)" fill="#3B5B78" />
              <rect x="14" y="9" width="15" height="14" rx="2" transform="rotate(6 21 16)" fill="#F0E7D2" />
              <path d="M6 15 C6 13.5 7.2 12.5 8.8 12.5 L15 12.5 L17.5 15 L30.2 15 C31.8 15 33 16.2 33 17.8 L32 29.5 C32 31 30.8 32.2 29.2 32.2 L8.8 32.2 C7.2 32.2 6 31 6 29.5 Z" fill="#DEAE4B" />
            </svg>
          </div>
          <div>
            <div class="text-[15.5px] font-bold text-[var(--ink-on-dark)]">本年新增</div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-on-dark-muted)]">
              共 {{ library.overview.yearBucket.total }} 项
            </div>
          </div>
        </div>
        <div class="text-right">
          <span class="serif-num block text-[22px] leading-[1.05] text-[var(--ink-on-dark)]">
            {{ library.overview.yearBucket.pending }}
          </span>
          <span class="mt-0.5 block text-[11px] text-[var(--ink-on-dark-muted)]">未整理</span>
        </div>
      </button>
    </div>

    <!-- Row 3: 2-Column Lower Workspace -->
    <div class="grid grid-cols-[1.12fr_1fr] items-stretch gap-3.5">
      <!-- Left: 专项整理与占用排行 -->
      <div class="flex flex-col gap-2.5">
        <div class="flex items-baseline justify-between">
          <h2 class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">专项整理与占用排行</h2>
          <button
            type="button"
            class="cursor-pointer rounded-md px-1.5 py-0.5 text-[12.5px] text-[var(--ink-muted)] hover:bg-black/5 hover:text-[var(--ink-primary)]"
            @click="library.toggleSortBy"
          >
            {{ library.sortBy === "size" ? "按占用排序" : "按数量排序" }}
          </button>
        </div>

        <div class="grid grid-cols-4 overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]">
          <button type="button" class="special-item" @click="library.setActiveView('smartclean')">
            <svg width="26" height="26" viewBox="0 0 34 34" fill="none">
              <rect x="13" y="9" width="14" height="17" rx="2.5" transform="rotate(8 20 17)" fill="#C4533C" stroke="#1E1D19" stroke-width="1.7" />
              <rect x="7" y="7" width="14" height="17" rx="2.5" transform="rotate(-6 14 15)" fill="#FAF5E8" stroke="#1E1D19" stroke-width="1.7" />
            </svg>
            <span class="text-[12px] font-semibold text-[#3A362F]">
              完全重复 ({{ library.overview.duplicatesCount }})
            </span>
          </button>

          <button type="button" class="special-item" @click="openCat('videos')">
            <svg width="26" height="26" viewBox="0 0 34 34" fill="none">
              <rect x="5" y="7" width="20" height="18" rx="3" fill="#FAF5E8" stroke="#1E1D19" stroke-width="1.9" />
              <path d="M14.5 12.8 L19.8 16 L14.5 19.2 Z" fill="#D8B35A" stroke="#1E1D19" stroke-width="1.3" />
              <circle cx="24" cy="23" r="5" fill="#3C5D7A" stroke="#FCF9F2" stroke-width="1.5" />
            </svg>
            <span class="text-[12px] font-semibold text-[#3A362F]">
              视频 ({{ library.overview.videosCount }})
            </span>
          </button>

          <button type="button" class="special-item" @click="openCat('screenshots')">
            <svg width="26" height="26" viewBox="0 0 34 34" fill="none">
              <rect x="11" y="11" width="12" height="12" fill="#E2C374" opacity="0.65" />
              <path d="M11 6 V22 C11 22.8 11.4 23 12 23 H28" stroke="#1E1D19" stroke-width="2.4" stroke-linecap="round" />
              <path d="M6 11 H22 C22.8 11 23 11.4 23 12 V28" stroke="#1E1D19" stroke-width="2.4" stroke-linecap="round" />
            </svg>
            <span class="text-[12px] font-semibold text-[#3A362F]">
              截图 ({{ library.overview.screenshotsCount }})
            </span>
          </button>

          <button type="button" class="special-item" style="border-right: none" @click="openCat('recordings')">
            <svg width="26" height="26" viewBox="0 0 34 34" fill="none">
              <rect x="5" y="8" width="24" height="17" rx="3.5" fill="#FAF5E8" stroke="#1E1D19" stroke-width="2" />
              <path d="M12 28 H22" stroke="#1E1D19" stroke-width="2" stroke-linecap="round" />
              <path d="M15.4 14 L20 16.5 L15.4 19 Z" fill="#3C5D7A" />
            </svg>
            <span class="text-[12px] font-semibold text-[#3A362F]">
              录屏 ({{ library.overview.recordingsCount }})
            </span>
          </button>
        </div>

        <div class="flex flex-1 flex-col overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]">
          <button
            v-for="item in library.sortedUsageItems.filter(i => settingsStore.supportsLivePhotoSlim || i.id !== 'livephotos')"
            :key="item.id"
            type="button"
            class="flex flex-1 cursor-pointer items-center border-b border-[var(--divider-light)] px-4 py-3 text-left transition last:border-b-0 hover:bg-[#F7F2E6]"
            @click="openCat(item.id as CategoryKey)"
          >
            <div class="mr-3 flex h-9 w-9 shrink-0 items-center justify-center">
              <svg v-if="item.id === 'screenshots'" width="28" height="28" viewBox="0 0 34 34" fill="none">
                <rect x="11" y="11" width="12" height="12" fill="#E2C374" opacity="0.72" />
                <path d="M11 6 V22 C11 22.8 11.4 23 12 23 H28" stroke="#1E1D19" stroke-width="2.5" stroke-linecap="round" />
                <path d="M6 11 H22 C22.8 11 23 11.4 23 12 V28" stroke="#1E1D19" stroke-width="2.5" stroke-linecap="round" />
              </svg>
              <svg v-else-if="item.id === 'livephotos'" width="28" height="28" viewBox="0 0 36 36" fill="none">
                <g transform="translate(17, 17)">
                  <path d="M0,0 L-12,0 A12,12 0 0,1 0,-12 Z" fill="#C4533C" />
                  <path d="M0,0 L0,-12 A12,12 0 0,1 12,0 Z" fill="#E0BC64" />
                  <path d="M0,0 L0,12 A12,12 0 0,1 -12,0 Z" fill="#8D8B86" />
                  <path d="M0,0 L12,0 A12,12 0 0,1 0,12 Z" fill="#3B6284" />
                </g>
              </svg>
              <svg v-else width="28" height="28" viewBox="0 0 34 34" fill="none">
                <rect x="4.5" y="7" width="21" height="18" rx="3" fill="#FAF5E8" stroke="#1E1D19" stroke-width="2" />
                <path d="M14.5 12.8 L20.2 16 L14.5 19.2 Z" fill="#D8B35A" stroke="#1E1D19" stroke-width="1.3" />
                <circle cx="25" cy="23.5" r="5" fill="#3C5D7A" stroke="#FCF9F2" stroke-width="1.5" />
              </svg>
            </div>
            <div class="min-w-0 flex-1">
              <div class="text-[15px] font-bold text-[var(--ink-primary)]">{{ item.title }}</div>
              <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
                {{ item.count === 0 ? item.desc : `${item.count} 项 · ${item.desc}` }}
              </div>
            </div>
            <div class="inline-flex items-center gap-1.5 text-[14.5px] font-bold text-[var(--ink-primary)]">
              <span class="serif-num">
                {{ item.count === 0 ? "0 项" : formatBytes(item.sizeBytes) }}
              </span>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
                <path d="M9 6l6 6-6 6" />
              </svg>
            </div>
          </button>
        </div>
      </div>

      <!-- Right: 照片库小发现 + 年度拍摄分布 -->
      <div class="flex flex-col gap-2.5">
        <div class="flex items-baseline justify-between">
          <h2 class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">照片库小发现</h2>
          <button
            type="button"
            class="cursor-pointer rounded-md px-1.5 py-0.5 text-[12.5px] text-[var(--ink-muted)] hover:bg-black/5 hover:text-[var(--ink-primary)]"
            @click="library.setActiveView('analytics')"
          >
            完整分析 ›
          </button>
        </div>

        <div class="overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]">
          <div class="grid grid-cols-2">
            <div class="border-r border-b border-[var(--divider-light)] px-4 py-3">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">记录跨度</div>
              <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
                <template v-if="library.overview.totalCount > 0">
                  <span class="serif-num mr-0.5">{{ library.overview.insights.spanYears }}</span>年
                  <span class="serif-num mr-0.5 ml-1">{{ library.overview.insights.spanMonths }}</span>个月
                </template>
                <template v-else>—</template>
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.spanRange }}
              </div>
            </div>
            <div class="border-b border-[var(--divider-light)] px-4 py-3">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一年</div>
              <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
                <template v-if="library.overview.insights.peakYear > 0">
                  <span class="serif-num mr-0.5">{{ library.overview.insights.peakYear }}</span>年
                </template>
                <template v-else>—</template>
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakYearCount }} 项记录
              </div>
            </div>
            <div class="border-r border-b border-[var(--divider-light)] px-4 py-3">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的月份</div>
              <div class="serif-num text-[18px] text-[var(--ink-primary)]">
                {{ library.overview.insights.peakMonth }}
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakMonthCount }} 项记录
              </div>
            </div>
            <div class="border-b border-[var(--divider-light)] px-4 py-3">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一天</div>
              <div class="serif-num text-[18px] text-[var(--ink-primary)]">
                {{ library.overview.insights.peakDay }}
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakDayCount }} 项记录
              </div>
            </div>
          </div>
          <div class="flex items-center justify-between px-4 py-2.5 text-[12.5px] text-[var(--ink-muted)]">
            <span>平均每月</span>
            <span>
              <strong class="serif-num text-[13.5px] text-[var(--ink-primary)]">
                {{ library.overview.insights.avgPerMonth }} 项
              </strong>
              · 按 {{ library.overview.insights.activeMonths }} 个有记录月份
            </span>
          </div>
        </div>

        <div class="flex flex-1 flex-col justify-between rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3">
          <div class="mb-2 flex items-baseline justify-between">
            <span class="text-[12.5px] font-bold text-[var(--ink-primary)]">年度拍摄分布</span>
            <span class="text-[11px] text-[var(--ink-muted)]">
              <template v-if="library.overview.insights.peakYear > 0">
                {{ library.overview.insights.peakYear }}年峰值 ·
                {{ library.overview.insights.peakYearCount }} 项
              </template>
              <template v-else>导入照片后自动生成分布</template>
            </span>
          </div>

          <div
            v-if="library.overview.insights.yearlyDistribution.length === 0"
            class="flex h-[54px] items-center justify-center text-[11.5px] text-[var(--ink-muted)]"
          >
            暂无年度拍摄数据
          </div>

          <div
            v-else
            class="grid h-[54px] items-end gap-2"
            :style="{
              gridTemplateColumns: `repeat(${library.overview.insights.yearlyDistribution.length}, minmax(0, 1fr))`
            }"
          >
            <div
              v-for="item in library.overview.insights.yearlyDistribution"
              :key="item.year"
              class="flex h-[54px] flex-col items-center justify-end gap-1"
              :title="`${item.year}年 · ${item.count} 项`"
            >
              <div class="flex h-[36px] w-full items-end justify-center">
                <div
                  class="w-full max-w-[28px] rounded-t-[6px] rounded-b-[3px] transition-all"
                  :class="
                    item.year === library.overview.insights.peakYear
                      ? 'bg-[var(--accent-red)]'
                      : 'bg-[#D8CEB9]'
                  "
                  :style="{ height: yearBarHeight(item.count) }"
                ></div>
              </div>
              <span
                class="text-[10.5px]"
                :class="
                  item.year === library.overview.insights.peakYear
                    ? 'font-bold text-[var(--accent-red)]'
                    : 'text-[var(--ink-muted)]'
                "
              >
                {{ item.year }}
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.desk-bucket-card {
  background: var(--card-dark);
  color: var(--ink-on-dark);
  border-radius: 18px;
  padding: 14px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border: 1px solid rgba(255, 250, 238, 0.06);
  cursor: pointer;
  text-align: left;
  transition: transform 0.16s ease, background-color 0.16s ease;
}

.desk-bucket-card:hover {
  background: var(--card-dark-hover);
  transform: translateY(-1px);
}

.special-item {
  background: transparent;
  border: none;
  border-right: 1px solid var(--divider-light);
  padding: 13px 4px 11px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  cursor: pointer;
  transition: background-color 0.15s ease;
}

.special-item:hover {
  background: #F7F2E6;
}
</style>
