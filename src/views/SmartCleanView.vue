<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import ScrollLoader from "@/components/ScrollLoader.vue";
import SimilarGroupCard from "@/components/gallery/SimilarGroupCard.vue";
import UtilityCleanupView from "@/components/gallery/UtilityCleanupView.vue";
import VirtualGallery from "@/components/gallery/VirtualGallery.vue";
import { useLibraryStore } from "@/stores/library";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();

type SmartTab = "groups" | "utility" | "gallery";
type GroupFilterKey = "all" | "exact" | "similar" | "raw_pair";

const PAGE_STEP = 12;
const AUTO_HIDE_MS = 4000;
const SCROLL_DOWN_DELTA = 10;
const SCROLL_UP_DELTA = 14;

const activeTab = ref<SmartTab>("groups");
const groupFilter = ref<GroupFilterKey>("all");
const visibleGroupLimit = ref<number>(PAGE_STEP);
const gallerySelectedIds = ref<Set<number>>(new Set());

const scrollContainerRef = ref<HTMLElement | null>(null);
const stickyHeaderRef = ref<HTMLElement | null>(null);
const isScrolled = ref(false);
const headerHidden = ref(false);
const headerHovered = ref(false);

let lastScrollTop = 0;
let directionDelta = 0;
let lastDirection: "up" | "down" | null = null;
let autoHideTimer: ReturnType<typeof setTimeout> | null = null;

function getHideThreshold(): number {
  return Math.max(120, stickyHeaderRef.value?.offsetHeight ?? 156);
}

function isHeaderKeyboardFocused(): boolean {
  const activeEl = document.activeElement;
  return (
    activeEl instanceof HTMLElement &&
    Boolean(stickyHeaderRef.value?.contains(activeEl)) &&
    activeEl.matches(":focus-visible")
  );
}

function clearAutoHideTimer() {
  if (autoHideTimer) {
    clearTimeout(autoHideTimer);
    autoHideTimer = null;
  }
}

function scheduleAutoHide() {
  clearAutoHideTimer();
  const el = scrollContainerRef.value;
  if (
    !el ||
    activeTab.value === "gallery" ||
    headerHovered.value ||
    isHeaderKeyboardFocused() ||
    el.scrollTop <= getHideThreshold()
  ) {
    return;
  }

  autoHideTimer = setTimeout(() => {
    autoHideTimer = null;
    const current = scrollContainerRef.value;
    if (
      !current ||
      activeTab.value === "gallery" ||
      headerHovered.value ||
      isHeaderKeyboardFocused() ||
      current.scrollTop <= getHideThreshold()
    ) {
      return;
    }
    headerHidden.value = true;
  }, AUTO_HIDE_MS);
}

function resetHeaderScroll() {
  clearAutoHideTimer();
  headerHidden.value = false;
  isScrolled.value = false;
  lastScrollTop = 0;
  directionDelta = 0;
  lastDirection = null;
  if (scrollContainerRef.value) {
    scrollContainerRef.value.scrollTop = 0;
  }
}

function handleScroll() {
  const el = scrollContainerRef.value;
  if (!el || activeTab.value === "gallery") return;

  const currentTop = Math.max(0, el.scrollTop);
  const delta = currentTop - lastScrollTop;
  lastScrollTop = currentTop;
  isScrolled.value = currentTop > 8;

  const hideThreshold = getHideThreshold();
  if (currentTop <= hideThreshold) {
    clearAutoHideTimer();
    headerHidden.value = false;
    directionDelta = 0;
    lastDirection = null;
    return;
  }

  if (Math.abs(delta) < 1) return;

  const dir: "up" | "down" = delta > 0 ? "down" : "up";
  if (dir !== lastDirection) {
    lastDirection = dir;
    directionDelta = 0;
  }
  directionDelta += Math.abs(delta);

  if (dir === "down") {
    if (directionDelta >= SCROLL_DOWN_DELTA) {
      clearAutoHideTimer();
      headerHidden.value = true;
    }
    return;
  }

  // 忽略触底橡皮筋回弹产生的向上位移
  const isAtBottomBounce =
    el.scrollHeight > el.clientHeight &&
    currentTop + el.clientHeight >= el.scrollHeight - 24;
  if (isAtBottomBounce) return;

  if (directionDelta >= SCROLL_UP_DELTA) {
    headerHidden.value = false;
    scheduleAutoHide();
  } else if (!headerHidden.value) {
    scheduleAutoHide();
  }
}

function handleHeaderMouseEnter() {
  headerHovered.value = true;
  clearAutoHideTimer();
}

function handleHeaderMouseLeave() {
  headerHovered.value = false;
  if (!headerHidden.value) {
    scheduleAutoHide();
  }
}

function handleHeaderFocusIn() {
  if (isHeaderKeyboardFocused()) {
    clearAutoHideTimer();
  }
}

function handleHeaderFocusOut(event: FocusEvent) {
  const nextTarget = event.relatedTarget as Node | null;
  if (nextTarget && stickyHeaderRef.value?.contains(nextTarget)) return;
  if (!headerHidden.value) {
    scheduleAutoHide();
  }
}

watch([activeTab, groupFilter], () => {
  visibleGroupLimit.value = PAGE_STEP;
  resetHeaderScroll();
});

const searchKeyword = ref(library.galleryFilter.search || "");
const mediaTypeFilter = ref<"all" | "image" | "video" | "screenshot">(
  library.galleryFilter.mediaType || "all"
);
const sortFilter = ref<"date_desc" | "size_desc">(
  (library.galleryFilter.sortBy as "date_desc" | "size_desc") || "date_desc"
);
const unreviewedOnly = ref(Boolean(library.galleryFilter.onlyUnreviewed));

let searchTimer: ReturnType<typeof setTimeout> | null = null;
watch([searchKeyword, mediaTypeFilter, sortFilter, unreviewedOnly], () => {
  if (searchTimer) clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    void library.loadGalleryPage(
      {
        search: searchKeyword.value,
        mediaType: mediaTypeFilter.value,
        sortBy: sortFilter.value,
        onlyUnreviewed: unreviewedOnly.value,
        offset: 0
      },
      false
    );
  }, 180);
});

const filteredGroups = computed(() => {
  if (groupFilter.value === "all") return library.assetGroups;
  if (groupFilter.value === "exact") {
    return library.assetGroups.filter(
      (g) => g.groupType === "exact" || g.groupType === "cloud_dup"
    );
  }
  if (groupFilter.value === "raw_pair") {
    return library.assetGroups.filter((g) => g.groupType === "raw_pair");
  }
  return library.assetGroups.filter(
    (g) => g.groupType === "burst" || g.groupType === "similar"
  );
});

const visibleGroups = computed(() =>
  filteredGroups.value.slice(0, visibleGroupLimit.value)
);

function showMoreGroups() {
  if (visibleGroups.value.length < filteredGroups.value.length) {
    visibleGroupLimit.value += PAGE_STEP;
  } else {
    void library.loadMoreGroups();
  }
}

const exactNonRecommendedTargets = computed(() => {
  const list: MediaAssetDto[] = [];
  for (const g of library.assetGroups) {
    if (g.groupType === "exact" || g.groupType === "cloud_dup") {
      for (const m of g.members) {
        if (!m.isRecommended) list.push(m.asset);
      }
    }
  }
  return list;
});

const exactReclaimableBytes = computed(() =>
  exactNonRecommendedTargets.value.reduce((acc, a) => acc + a.fileSize, 0)
);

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

async function handleCleanAllExact() {
  if (exactNonRecommendedTargets.value.length === 0) return;
  await library.cleanAssets(exactNonRecommendedTargets.value, "duplicates");
}

async function handleCleanUtility(targets: MediaAssetDto[], category: string) {
  await library.cleanAssets(targets, category);
}

async function handleCleanGallerySelected() {
  if (gallerySelectedItems.value.length === 0) return;
  const targets = gallerySelectedItems.value;
  const res = await library.cleanAssets(targets, "all");
  if (res.deletedCount === 0) return;
  const failedSet = new Set(res.failedIds);
  const next = new Set(gallerySelectedIds.value);
  for (const t of targets) {
    if (!failedSet.has(t.id)) {
      next.delete(t.id);
    }
  }
  gallerySelectedIds.value = next;
}

onBeforeUnmount(() => {
  clearAutoHideTimer();
  if (searchTimer) clearTimeout(searchTimer);
});
</script>

<template>
  <div
    ref="scrollContainerRef"
    class="flex min-h-0 flex-1 flex-col px-6 pb-5"
    :class="activeTab === 'gallery' ? 'overflow-hidden' : 'overflow-x-hidden overflow-y-auto'"
    @scroll.passive="handleScroll"
  >
    <!-- 顶部统一吸顶栏：下滚收起、上滚悬浮展示、停留 4 秒自动隐藏 -->
    <div
      ref="stickyHeaderRef"
      class="sticky top-0 z-20 -mx-6 flex shrink-0 flex-col gap-3.5 border-b px-6 pt-4 pb-3.5 transition-[transform,opacity,background-color,box-shadow,border-color] duration-[240ms] ease-out"
      :class="[
        activeTab !== 'gallery' && isScrolled
          ? 'border-[var(--card-border)]/85 bg-[#F4EFE2]/92 shadow-[0_8px_22px_rgba(24,22,18,0.08)] backdrop-blur-md'
          : 'border-transparent bg-transparent',
        activeTab !== 'gallery' && headerHidden
          ? 'pointer-events-none -translate-y-[calc(100%+12px)] opacity-0'
          : 'translate-y-0 opacity-100'
      ]"
      @mouseenter="handleHeaderMouseEnter"
      @mouseleave="handleHeaderMouseLeave"
      @focusin="handleHeaderFocusIn"
      @focusout="handleHeaderFocusOut"
    >
      <slot name="header" />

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
            重复与相似组 ({{ library.moreGroups ? library.overview.similarGroupsCount : library.assetGroups.length }})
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
            虚拟滚动画廊 ({{ library.galleryTotalCount }})
          </button>
        </div>

        <button
          v-if="activeTab === 'groups' && exactNonRecommendedTargets.length > 0"
          type="button"
          class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-1.5 text-[12.5px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
          @click="handleCleanAllExact"
        >
          清理{{ library.moreGroups ? "已加载的" : "全部" }}完全重复 {{ exactNonRecommendedTargets.length }} 张（释放
          {{ formatBytes(exactReclaimableBytes) }}）
        </button>

        <button
          v-if="activeTab === 'gallery' && gallerySelectedItems.length > 0"
          type="button"
          class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-1.5 text-[12.5px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
          @click="handleCleanGallerySelected"
        >
          清理已选 {{ gallerySelectedItems.length }} 项（释放 {{ formatBytes(gallerySelectedBytes) }}）
        </button>
      </div>

      <!-- 重复与相似组分类筛选条 -->
      <div v-if="activeTab === 'groups' && library.assetGroups.length > 0" class="flex flex-wrap items-center gap-2">
        <button
          v-for="tab in [
            { key: 'all', label: '全部分组' },
            { key: 'exact', label: '完全重复' },
            { key: 'similar', label: '连拍与相似' },
            { key: 'raw_pair', label: 'RAW + JPG' }
          ]"
          :key="tab.key"
          type="button"
          class="cursor-pointer rounded-full border px-3 py-1 text-[11.5px] font-semibold transition"
          :class="
            groupFilter === tab.key
              ? 'border-[var(--card-dark)] bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-secondary)] hover:bg-[#F7F2E6]'
          "
          @click="groupFilter = tab.key as GroupFilterKey"
        >
          {{ tab.label }}
        </button>
      </div>
    </div>

    <!-- Tab 1: 相似与完全重复组对比 -->
    <div v-if="activeTab === 'groups'" class="flex flex-col gap-3.5">

      <div
        v-if="filteredGroups.length === 0 && !library.moreGroups"
        class="flex flex-col items-center justify-center gap-2 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] py-14 text-[var(--ink-muted)]"
      >
        <div class="text-[32px]">🐾</div>
        <div class="text-[15px] font-bold text-[var(--ink-primary)]">暂未发现匹配的重复或相似组</div>
        <div class="text-[12px]">点击右上角「导入照片源」扫描本地目录，流水线将自动聚类并推荐最佳照片</div>
      </div>

      <SimilarGroupCard
        v-for="group in visibleGroups"
        :key="group.groupId"
        :group="group"
        @clean="handleCleanGroup"
      />

      <button
        v-if="library.groupsError && visibleGroups.length === filteredGroups.length"
        class="py-2 text-[13px] text-[var(--accent-red)]"
        @click="library.loadMoreGroups"
      >分组加载失败，点击重试</button>
      <ScrollLoader
        v-else-if="!library.groupsLoading && (visibleGroups.length < filteredGroups.length || library.moreGroups)"
        :key="groupFilter + ':' + visibleGroups.length + ':' + library.assetGroups.length"
        @load="showMoreGroups"
      />
    </div>

    <!-- Tab 2: 废片分类审查 -->
    <UtilityCleanupView
      v-else-if="activeTab === 'utility'"
      :items="library.utilityAssets"
      @clean="handleCleanUtility"
    />

    <!-- Tab 3: @tanstack/vue-virtual 十万级虚拟画廊 -->
    <div v-else class="flex min-h-0 flex-1 flex-col gap-2.5">
      <div class="flex shrink-0 flex-wrap items-center justify-between gap-2.5 rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-2.5">
        <div class="flex flex-wrap items-center gap-2">
          <input
            v-model="searchKeyword"
            type="search"
            placeholder="搜索文件名…"
            class="w-[180px] rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] text-[var(--ink-primary)] outline-none focus:border-[var(--accent-red)]"
          />
          <select
            v-model="mediaTypeFilter"
            class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-semibold text-[var(--ink-primary)] outline-none"
          >
            <option value="all">全部媒体</option>
            <option value="image">仅照片</option>
            <option value="video">仅视频</option>
            <option value="screenshot">仅截图</option>
          </select>
          <select
            v-model="sortFilter"
            class="rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-semibold text-[var(--ink-primary)] outline-none"
          >
            <option value="date_desc">按拍摄时间</option>
            <option value="size_desc">按文件体积</option>
          </select>
          <label class="inline-flex cursor-pointer items-center gap-1.5 text-[12px] font-semibold text-[var(--ink-secondary)]">
            <input v-model="unreviewedOnly" type="checkbox" class="accent-[var(--accent-red)]" />
            <span>仅看未整理</span>
          </label>
        </div>

        <span class="text-[11.5px] text-[var(--ink-muted)]">
          已加载 {{ library.galleryAssets.length }} / {{ library.galleryTotalCount }} 项
        </span>
      </div>

      <VirtualGallery
        :items="library.galleryAssets"
        :selected-ids="gallerySelectedIds"
        @toggle="toggleGalleryAsset"
      >
        <button
          v-if="library.galleryError"
          class="w-full py-2 text-[13px] text-[var(--accent-red)]"
          @click="library.loadGalleryPage(undefined, library.galleryAssets.length > 0)"
        >画廊加载失败，点击重试</button>
        <ScrollLoader
          v-else-if="!library.galleryLoading && library.galleryAssets.length < library.galleryTotalCount"
          @load="library.loadGalleryPage(undefined, true)"
        />
      </VirtualGallery>
    </div>
  </div>
</template>
