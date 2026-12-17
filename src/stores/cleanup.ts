import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useLibraryStore } from "@/stores/library";
import type { AssetPageDto, CategoryKey, ContentTag, MediaAssetDto } from "@/types/media";

export const CATEGORY_META: Record<
  CategoryKey,
  { title: string; subtitle: string }
> = {
  random: { title: "随机整理", subtitle: "每次抽取最多 10 项未整理媒体快速筛选" },
  unreviewed: { title: "待整理媒体", subtitle: "尚未标记保留或清理的照片与视频" },
  onthisday: { title: "往年今日", subtitle: "回顾历年今日拍摄的照片" },
  week: { title: "本周新增", subtitle: "整理本周新拍摄或保存的媒体" },
  month: { title: "本月新增", subtitle: "整理本月尚未归档的媒体" },
  year: { title: "本年新增", subtitle: "整理本年度累计未整理项" },
  duplicates: { title: "完全重复", subtitle: "BLAKE3 / 特征校验完全一致的重复项" },
  videos: { title: "视频整理", subtitle: "按体积排行快速清理冗余视频" },
  screenshots: { title: "截图整理", subtitle: "系统截图 · 建议定期清理" },
  recordings: { title: "屏幕录制", subtitle: "系统录屏文件通常占用较大空间" },
  livephotos: { title: "Live Photos", subtitle: "包含动态片段的实况照片，支持转静态图瘦身" },
  largevideos: { title: "大视频", subtitle: "单项超过阈值的超清视频" },
  utility: { title: "废片与低价值内容", subtitle: "过期凭证、二维码与失焦模糊项" },
  all: { title: "全部照片与视频", subtitle: "当前索引的全部媒体" }
};

export const useCleanupStore = defineStore("cleanup", () => {
  const modalOpen = ref(false);
  const currentCategory = ref<CategoryKey>("random");
  const customModalTitle = ref<string | null>(null);
  const customModalSubtitle = ref<string | null>(null);
  const currentSourceRoot = ref<string | undefined>(undefined);
  const currentAlbumLocalId = ref<string | undefined>(undefined);
  const currentScoreRange = ref<{ min: number; max: number } | undefined>(undefined);
  const modalItems = ref<MediaAssetDto[]>([]);
  const modalLoading = ref(false);
  const selectedIds = ref<Set<number>>(new Set());

  // 划一划（Swipe Triage）状态
  const swipeFilterCategory = ref<CategoryKey>("unreviewed");
  const swipeDeck = ref<MediaAssetDto[]>([]);
  const swipeIndex = ref(0);
  const swipeMarkedIds = ref<number[]>([]);

  const selectedItems = computed(() =>
    modalItems.value.filter((i) => selectedIds.value.has(i.id))
  );

  const unselectedItems = computed(() =>
    modalItems.value.filter((i) => !selectedIds.value.has(i.id))
  );

  const selectedLocalBytes = computed(() =>
    selectedItems.value
      .filter((i) => !i.isCloudOnly)
      .reduce((acc, i) => acc + i.fileSize, 0)
  );

  const selectedCloudBytes = computed(() =>
    selectedItems.value
      .filter((i) => i.isCloudOnly)
      .reduce((acc, i) => acc + i.fileSize, 0)
  );

  const selectedTotalBytes = computed(
    () => selectedLocalBytes.value + selectedCloudBytes.value
  );

  const currentSwipeAsset = computed<MediaAssetDto | null>(() => {
    if (swipeDeck.value.length === 0) return null;
    const clamped = Math.max(
      0,
      Math.min(swipeIndex.value, swipeDeck.value.length - 1)
    );
    return swipeDeck.value[clamped] || null;
  });

  const markedSwipeAssets = computed(() =>
    swipeDeck.value.filter((p) => swipeMarkedIds.value.includes(p.id))
  );

  const markedSwipeBytes = computed(() =>
    markedSwipeAssets.value.reduce((acc, p) => acc + p.fileSize, 0)
  );

  async function openCategoryModal(
    category: CategoryKey,
    options?: {
      sourceRoot?: string;
      albumLocalId?: string;
      scoreMin?: number;
      scoreMax?: number;
      title?: string;
      subtitle?: string;
    }
  ) {
    currentCategory.value = category;
    currentSourceRoot.value = options?.sourceRoot;
    currentAlbumLocalId.value = options?.albumLocalId;
    currentScoreRange.value =
      options?.scoreMin !== undefined && options?.scoreMax !== undefined
        ? { min: options.scoreMin, max: options.scoreMax }
        : undefined;
    customModalTitle.value = options?.title ?? null;
    customModalSubtitle.value = options?.subtitle ?? null;
    modalOpen.value = true;
    await resetModalPage();
  }

  let pager: ((offset: number) => Promise<AssetPageDto>) | undefined;
  const modalTotal = ref(0);
  const modalError = ref(false);
  const modalHasMore = computed(() => modalItems.value.length < modalTotal.value);

  async function resetModalPage() {
    selectedIds.value = new Set();
    modalItems.value = [];
    modalTotal.value = 0;
    modalLoading.value = false;
    pager = useLibraryStore().createAssetPager(
      currentCategory.value, currentSourceRoot.value,
      currentAlbumLocalId.value, currentScoreRange.value
    );
    await loadModalPage();
  }

  async function loadModalPage() {
    const request = pager;
    if (!request || modalLoading.value) return;
    modalLoading.value = true;
    modalError.value = false;
    try {
      const page = await request(modalItems.value.length);
      if (request !== pager) return;
      modalItems.value.push(...page.items);
      modalTotal.value = currentCategory.value === "random" || !page.items.length
        ? modalItems.value.length : page.totalCount;
    } catch {
      if (request === pager) modalError.value = true;
    } finally {
      if (request === pager) modalLoading.value = false;
    }
  }

  function closeModal() {
    pager = undefined;
    modalItems.value = [];
    modalOpen.value = false;
    selectedIds.value = new Set();
    customModalTitle.value = null;
    customModalSubtitle.value = null;
    currentSourceRoot.value = undefined;
    currentAlbumLocalId.value = undefined;
    currentScoreRange.value = undefined;
  }

  function toggleItemSelection(id: number) {
    const next = new Set(selectedIds.value);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    selectedIds.value = next;
  }

  function toggleSelectAll() {
    if (
      modalItems.value.length > 0 &&
      selectedIds.value.size === modalItems.value.length
    ) {
      selectedIds.value = new Set();
    } else {
      selectedIds.value = new Set(modalItems.value.map((i) => i.id));
    }
  }

  async function confirmModalCleanup() {
    const library = useLibraryStore();
    const targets = selectedItems.value;
    if (targets.length === 0) return;

    const res = await library.cleanAssets(targets, currentCategory.value);
    if (res.deletedCount === 0) return;

    const failedSet = new Set(res.failedIds);
    const removedSet = new Set(
      targets.filter((t) => !failedSet.has(t.id)).map((t) => t.id)
    );
    swipeDeck.value = swipeDeck.value.filter((p) => !removedSet.has(p.id));
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => !removedSet.has(id));
    closeModal();
  }

  async function markUnselectedAsReviewed() {
    const library = useLibraryStore();
    const toKeep = unselectedItems.value;
    if (toKeep.length === 0) return;
    await library.markAssetsReviewed(
      toKeep.map((i) => i.id),
      true
    );
    library.showToast(`已将未选中的 ${toKeep.length} 项标记为「已整理保留」`);
    closeModal();
  }

  async function slimSelectedLivePhotos() {
    const library = useLibraryStore();
    const targets = selectedItems.value;
    if (targets.length === 0) return;
    const previous = pager;
    await library.slimLivePhotos(targets);
    if (previous === pager) await resetModalPage();
  }

  const swipeTags = ref<ContentTag[]>([]);
  const swipeLoading = ref(false);
  const swipeHasMore = ref(false);
  let swipeRequest = 0;

  async function refreshSwipeDeck(category = swipeFilterCategory.value, tags = swipeTags.value) {
    swipeFilterCategory.value = category;
    swipeTags.value = category === "videos" ? [] : [...tags];
    swipeDeck.value = [];
    swipeIndex.value = 0;
    swipeHasMore.value = false;
    await loadSwipePage();
  }

  async function loadSwipePage() {
    const library = useLibraryStore();
    const request = ++swipeRequest;
    const category = swipeFilterCategory.value;
    const offset = swipeDeck.value.length;
    swipeLoading.value = true;
    try {
      const page = await library.createAssetPager(category, undefined, undefined, undefined, [...swipeTags.value])(offset);
      if (request !== swipeRequest) return;
      swipeDeck.value.push(...page.items);
      swipeHasMore.value = category !== "random" && page.items.length > 0 &&
        swipeDeck.value.length < page.totalCount;
    } catch (err) {
      if (request === swipeRequest) library.showToast(`读取分类失败：${String(err)}`);
    } finally {
      if (request === swipeRequest) swipeLoading.value = false;
    }
  }

  function toggleSwipeTag(tag?: ContentTag) {
    const tags = swipeTags.value;
    return refreshSwipeDeck(swipeFilterCategory.value, !tag ? [] :
      tags.includes(tag) ? tags.filter((t) => t !== tag) : [...tags, tag]);
  }

  function swipePrev() {
    if (swipeDeck.value.length <= 1) return;
    swipeIndex.value =
      (swipeIndex.value - 1 + swipeDeck.value.length) % swipeDeck.value.length;
  }

  function swipeNext() {
    if (swipeDeck.value.length <= 1) return;
    swipeIndex.value = (swipeIndex.value + 1) % swipeDeck.value.length;
  }

  function swipeJumpTo(id: number) {
    const idx = swipeDeck.value.findIndex((p) => p.id === id);
    if (idx >= 0) swipeIndex.value = idx;
  }

  async function swipeKeepCurrent() {
    const cur = currentSwipeAsset.value;
    if (!cur) return;
    const library = useLibraryStore();
    await library.markAssetsReviewed([cur.id], true);
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
    if (swipeFilterCategory.value === "unreviewed") {
      swipeDeck.value = swipeDeck.value.filter((p) => p.id !== cur.id);
      if (swipeIndex.value >= swipeDeck.value.length) {
        swipeIndex.value = Math.max(0, swipeDeck.value.length - 1);
      }
    } else {
      swipeNext();
    }
    library.showToast(`已保留并标记已整理：${cur.filename}`);
  }

  function swipeToggleMarkCurrent() {
    const cur = currentSwipeAsset.value;
    if (!cur) return;
    const library = useLibraryStore();
    if (swipeMarkedIds.value.includes(cur.id)) {
      swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
      library.showToast(`已取消标记 ${cur.filename}`);
    } else {
      swipeMarkedIds.value = [...swipeMarkedIds.value, cur.id];
      library.showToast(`已标记 ${cur.filename}，完成后统一移入废纸篓`);
    }
  }

  function swipeUnmark(id: number) {
    swipeMarkedIds.value = swipeMarkedIds.value.filter((x) => x !== id);
  }

  function swipeClearMarked() {
    if (swipeMarkedIds.value.length === 0) return;
    const library = useLibraryStore();
    const visible = new Set(markedSwipeAssets.value.map((item) => item.id));
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => !visible.has(id));
    library.showToast("已清空当前列表的待删标记");
  }

  async function swipeDeleteCurrentDirect(): Promise<boolean> {
    const cur = currentSwipeAsset.value;
    if (!cur) return false;
    const library = useLibraryStore();
    const res = await library.cleanAssets([cur], "swipe");
    if (res.deletedCount === 0 || res.failedIds.includes(cur.id)) {
      return false;
    }
    swipeDeck.value = swipeDeck.value.filter((p) => p.id !== cur.id);
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
    if (swipeIndex.value >= swipeDeck.value.length) {
      swipeIndex.value = Math.max(0, swipeDeck.value.length - 1);
    }
    return true;
  }

  async function finishSwipeMarkedCleanup() {
    const targets = markedSwipeAssets.value;
    if (targets.length === 0) return;
    const library = useLibraryStore();
    const res = await library.cleanAssets(targets, "swipe");
    if (res.deletedCount === 0) return;

    const failedSet = new Set(res.failedIds);
    const removedSet = new Set(
      targets.filter((t) => !failedSet.has(t.id)).map((t) => t.id)
    );
    swipeDeck.value = swipeDeck.value.filter((p) => !removedSet.has(p.id));
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => !removedSet.has(id));
    swipeIndex.value = Math.min(
      swipeIndex.value,
      Math.max(0, swipeDeck.value.length - 1)
    );
  }

  return {
    modalOpen,
    currentCategory,
    customModalTitle,
    customModalSubtitle,
    currentSourceRoot,
    modalItems,
    modalLoading,
    modalError,
    modalTotal,
    modalHasMore,
    loadModalPage,
    selectedIds,
    selectedItems,
    unselectedItems,
    selectedLocalBytes,
    selectedCloudBytes,
    selectedTotalBytes,
    swipeFilterCategory,
    swipeTags,
    swipeLoading,
    swipeHasMore,
    loadSwipePage,
    toggleSwipeTag,
    swipeDeck,
    swipeIndex,
    swipeMarkedIds,
    currentSwipeAsset,
    markedSwipeAssets,
    markedSwipeBytes,
    openCategoryModal,
    closeModal,
    toggleItemSelection,
    toggleSelectAll,
    confirmModalCleanup,
    markUnselectedAsReviewed,
    slimSelectedLivePhotos,
    refreshSwipeDeck,
    swipePrev,
    swipeNext,
    swipeJumpTo,
    swipeKeepCurrent,
    swipeToggleMarkCurrent,
    swipeUnmark,
    swipeClearMarked,
    swipeDeleteCurrentDirect,
    finishSwipeMarkedCleanup
  };
});
