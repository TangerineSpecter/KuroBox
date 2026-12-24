<script setup lang="ts">
import { computed } from "vue";
import AppLogoIcon from "@/components/common/AppLogoIcon.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { CategoryKey, DesktopViewKey } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();

const appVersion = __APP_VERSION__;

const totalAlbumsBadge = computed(
  () => (settingsStore.supportsLivePhotoSlim ? 6 : 5) + library.scanSources.length + library.photoKitAlbums.length
);

const semanticVectorBadge = computed(() => {
  const count = library.isDemoMode
    ? library.galleryAssets.filter((a) => a.mediaType === "image").length
    : settingsStore.semantic.count;
  if (!count) return "";
  if (count >= 10000) return `${(count / 10000).toFixed(1)}万`;
  return String(count);
});

function selectView(view: DesktopViewKey) {
  library.setActiveView(view);
}

function openQuickCategory(cat: CategoryKey) {
  cleanup.openCategoryModal(cat);
}
</script>

<template>
  <aside
    class="relative z-10 flex w-[228px] shrink-0 flex-col gap-4 overflow-y-auto border-r border-[#DFD7C4] bg-[var(--sidebar-bg)] px-3.5 pt-[18px] pb-3.5"
    aria-label="桌面端侧边栏"
  >
    <!-- 品牌标识 -->
    <div class="flex items-center gap-2.5 px-1.5">
      <div class="flex h-[38px] w-[38px] shrink-0 items-center justify-center" aria-hidden="true">
        <AppLogoIcon
          :icon="settingsStore.settings.appIcon"
          :backdrop="settingsStore.settings.appIconBackdrop"
          :size="38"
          class="drop-shadow-[0_3px_8px_rgba(45,38,26,0.14)]"
        />
      </div>
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-1.5">
          <span class="truncate text-[17.5px] leading-[1.15] font-extrabold text-[var(--ink-primary)]">
            黑猫相册
          </span>
          <span class="brand-version-plate serif-num" :title="`当前版本 ${appVersion}`">
            {{ appVersion }}
          </span>
        </div>
        <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">KuroBox · Studio</div>
      </div>
    </div>

    <!-- 主视图导航 -->
    <div class="flex flex-col gap-1">
      <div class="px-2.5 pb-1 text-[11px] font-bold tracking-[0.04em] text-[var(--ink-muted)]">视图</div>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'workspace' }"
        @click="selectView('workspace')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <rect x="3" y="3" width="7" height="9" rx="2" />
            <rect x="14" y="3" width="7" height="5" rx="2" />
            <rect x="14" y="12" width="7" height="9" rx="2" />
            <rect x="3" y="16" width="7" height="5" rx="2" />
          </svg>
          <span>整理工作台</span>
        </span>
      </button>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'analytics' }"
        @click="selectView('analytics')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M3 3v18h18" />
            <path d="M7 15l4-4 4 3 5-6" />
          </svg>
          <span>照片库分析</span>
        </span>
      </button>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'smartclean' }"
        @click="selectView('smartclean')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3l2.2 4.8L19 10l-4.8 2.2L12 17l-2.2-4.8L5 10l4.8-2.2z" />
            <path d="M5 19l1-2M19 19l-1-2" />
          </svg>
          <span>智能去重审查</span>
        </span>
        <span class="desk-badge">{{ library.overview.similarGroupsCount }}</span>
      </button>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'albums' }"
        @click="selectView('albums')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
          </svg>
          <span>我的相册</span>
        </span>
        <span class="desk-badge">{{ totalAlbumsBadge }}</span>
      </button>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'swipe' }"
        @click="selectView('swipe')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <rect x="4" y="5" width="16" height="14" rx="3" />
            <path d="M9 12h6" />
            <path d="M12.5 9.5L15 12l-2.5 2.5" />
          </svg>
          <span>划一划</span>
        </span>
        <span class="desk-badge">{{ cleanup.swipeDeck.length }}</span>
      </button>

      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'graph' }"
        @click="selectView('graph')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="6.5" cy="7" r="2.5" />
            <circle cx="17.5" cy="7.5" r="2.5" />
            <circle cx="12" cy="17.5" r="2.5" />
            <path d="M8.8 7.8l6.2-.2M7.6 9.3l3.3 6.1M16.3 9.7l-3.2 5.7" />
          </svg>
          <span>照片星图</span>
        </span>
        <span v-if="semanticVectorBadge" class="desk-badge">{{ semanticVectorBadge }}</span>
      </button>
    </div>

    <!-- 按时间待整理 -->
    <div class="flex flex-col gap-1">
      <div class="px-2.5 pb-1 text-[11px] font-bold tracking-[0.04em] text-[var(--ink-muted)]">
        按时间待整理
      </div>
      <button type="button" class="desk-nav-btn" @click="openQuickCategory('week')">
        <span>本周新增</span>
        <span class="desk-badge">{{ library.overview.weekBucket.pending }}</span>
      </button>
      <button type="button" class="desk-nav-btn" @click="openQuickCategory('month')">
        <span>本月新增</span>
        <span class="desk-badge">{{ library.overview.monthBucket.pending }}</span>
      </button>
      <button type="button" class="desk-nav-btn" @click="openQuickCategory('year')">
        <span>本年新增</span>
        <span class="desk-badge">{{ library.overview.yearBucket.pending }}</span>
      </button>
    </div>

    <!-- 摄影与管理 -->
    <div class="flex flex-col gap-1">
      <div class="px-2.5 pb-1 text-[11px] font-bold tracking-[0.04em] text-[var(--ink-muted)]">
        摄影与管理
      </div>
      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'culling' }"
        @click="selectView('culling')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
          </svg>
          <span>摄影选片</span>
        </span>
        <span v-if="library.overview.insights.device.rawCount > 0" class="desk-badge">
          {{ library.overview.insights.device.rawCount }} RAW
        </span>
      </button>
      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'folders' }"
        @click="selectView('folders')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
          </svg>
          <span>文件夹目录</span>
        </span>
        <span class="desk-badge">{{ library.scanSources.length }}</span>
      </button>
      <button
        type="button"
        class="desk-nav-btn"
        :class="{ active: library.activeView === 'people' }"
        @click="selectView('people')"
      >
        <span class="flex items-center gap-2.5">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
            <circle cx="9" cy="7" r="4" />
            <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
            <path d="M16 3.13a4 4 0 0 1 0 7.75" />
          </svg>
          <span>人物管理</span>
        </span>
      </button>
    </div>

    <!-- 底部存储概览与设置 -->
    <div class="mt-auto rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3 py-2.5">
      <div class="mb-1.5 flex items-baseline justify-between text-[11.5px] text-[var(--ink-muted)]">
        <span>总占用空间</span>
        <strong class="serif-num text-[13.5px] text-[var(--ink-primary)]">
          {{ formatBytes(library.overview.totalBytes) }}
        </strong>
      </div>
      <div class="mb-2.5 flex h-[6px] overflow-hidden rounded-full bg-[#E7DFCE]">
        <div
          class="h-full bg-[var(--accent-gold-bar)] transition-all duration-300"
          :style="{ width: `${library.photoPercent}%` }"
        ></div>
        <div
          class="h-full bg-[var(--accent-red)] transition-all duration-300"
          :style="{ width: `${library.videoPercent}%` }"
        ></div>
      </div>
      <button
        type="button"
        class="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1.5 text-[12px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#F1EADB]"
        @click="settingsStore.openSettings()"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
          <path
            d="M19.14 12.94c.04-.31.06-.63.06-.94s-.02-.63-.06-.94l2.03-1.58a.5.5 0 0 0 .12-.64l-1.92-3.32a.5.5 0 0 0-.6-.22l-2.39.96a7.1 7.1 0 0 0-1.63-.94l-.36-2.54a.5.5 0 0 0-.49-.42h-3.84a.5.5 0 0 0-.49.42l-.36 2.54c-.58.23-1.12.54-1.63.94l-2.39-.96a.5.5 0 0 0-.6.22L2.71 8.84a.5.5 0 0 0 .12.64l2.03 1.58c-.04.31-.06.63-.06.94s.02.63.06.94l-2.03 1.58a.5.5 0 0 0-.12.64l1.92 3.32c.13.22.4.3.6.22l2.39-.96c.51.4 1.05.71 1.63.94l.36 2.54c.05.24.25.42.49.42h3.84c.24 0 .44-.18.49-.42l.36-2.54c.58-.23 1.12-.54 1.63-.94l2.39.96c.21.08.47 0 .6-.22l1.92-3.32a.5.5 0 0 0-.12-.64l-2.03-1.58ZM12 15.6A3.6 3.6 0 1 1 12 8.4a3.6 3.6 0 0 1 0 7.2Z"
          />
        </svg>
        <span>偏好设置</span>
      </button>
    </div>
  </aside>
</template>

<style scoped>
.desk-nav-btn {
  width: 100%;
  border: none;
  background: transparent;
  border-radius: 12px;
  padding: 9px 11px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 13.5px;
  font-weight: 600;
  color: #46423A;
  cursor: pointer;
  transition: background-color 0.15s ease, color 0.15s ease;
  text-align: left;
}

.desk-nav-btn:hover {
  background: rgba(30, 29, 25, 0.06);
  color: var(--ink-primary);
}

.desk-nav-btn.active {
  background: var(--card-dark);
  color: var(--ink-on-dark);
  box-shadow: 0 3px 8px rgba(28, 27, 23, 0.16);
}

.desk-badge {
  font-size: 11.5px;
  font-weight: 600;
  padding: 1px 7px;
  border-radius: 999px;
  background: rgba(30, 29, 25, 0.08);
  color: var(--ink-secondary);
  font-family: var(--font-display);
  font-variant-numeric: tabular-nums;
}

.desk-nav-btn.active .desk-badge {
  background: rgba(255, 250, 238, 0.16);
  color: var(--ink-on-dark);
}

.brand-version-plate {
  position: relative;
  display: inline-flex;
  align-items: center;
  padding: 2.5px 9px;
  border-radius: 5px;
  font-size: 10px;
  font-weight: 700;
  line-height: 1.15;
  letter-spacing: 0.04em;
  color: #EBD499;
  background: linear-gradient(180deg, #2B2822 0%, #1B1A16 100%);
  border: 1px solid rgba(206, 179, 114, 0.72);
  box-shadow:
    inset 0 1px 0 rgba(246, 227, 176, 0.22),
    inset 0 -1px 0 rgba(0, 0, 0, 0.45),
    0 1px 2px rgba(28, 27, 23, 0.16);
  transform: translateY(0.5px);
  white-space: nowrap;
  flex-shrink: 0;
  transition: border-color 0.18s ease, box-shadow 0.18s ease;
}

.brand-version-plate::before,
.brand-version-plate::after {
  content: "";
  position: absolute;
  top: 50%;
  width: 2.2px;
  height: 2.2px;
  border-radius: 999px;
  transform: translateY(-50%);
  background: radial-gradient(circle at 35% 35%, #F7E7B8 0%, #B79348 100%);
  box-shadow: 0 0.5px 0 rgba(0, 0, 0, 0.65);
}

.brand-version-plate::before {
  left: 3.5px;
}

.brand-version-plate::after {
  right: 3.5px;
}

.brand-version-plate:hover {
  border-color: #DFC27A;
  box-shadow:
    inset 0 1px 0 rgba(246, 227, 176, 0.3),
    inset 0 -1px 0 rgba(0, 0, 0, 0.45),
    0 2px 5px rgba(28, 27, 23, 0.22);
}
</style>
