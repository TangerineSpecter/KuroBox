import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { resolveCleanupRetention } from "@/utils/stateInvariants";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { AssetPageDto, AssetQueryFilter, CategoryKey, ContentTag, MediaAssetDto } from "@/types/media";

export const CATEGORY_META: Record<
  CategoryKey,
  { title: string; subtitle: string }
> = {
  smart_recommend: { title: "AI 猜你想删", subtitle: "根据你的保留与删除习惯本地推理，优先推荐最可能想删的照片" },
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
  const currentContentTags = ref<ContentTag[] | undefined>(undefined);
  const currentTakenRange = ref<{ start: number; end: number } | undefined>(undefined);
  const currentTakenHour = ref<number | undefined>(undefined);
  const currentTakenWeekday = ref<number | undefined>(undefined);
  const currentSortBy = ref<AssetQueryFilter["sortBy"] | undefined>(undefined);
  const modalItems = ref<MediaAssetDto[]>([]);
  const modalLoading = ref(false);
  const selectedIds = ref<Set<number>>(new Set());

  const reviewActive = computed(() =>
    modalOpen.value && modalItems.value.length > 0
  );
  const keptIds = ref(new Set<number>());
  const savingReview = ref(false);

  function decide(id: number, choice: "keep" | "trash" | "skip") {
    keptIds.value.delete(id);
    selectedIds.value.delete(id);
    if (choice === "keep") keptIds.value.add(id);
    if (choice === "trash") selectedIds.value.add(id);
  }

  // 划一划（Swipe Triage）状态
  const swipeFilterCategory = ref<CategoryKey>("unreviewed");
  const swipeDeck = ref<MediaAssetDto[]>([]);
  const swipeIndex = ref(0);
  const swipeMarkedIds = ref<number[]>([]);

  const selectedItems = computed(() =>
    modalItems.value.filter((i) => selectedIds.value.has(i.id))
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

  const markedSwipeIdSet = computed(() => new Set(swipeMarkedIds.value));

  const markedSwipeAssets = computed(() =>
    swipeDeck.value.filter((p) => markedSwipeIdSet.value.has(p.id))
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
      contentTags?: ContentTag[];
      takenStart?: number;
      takenEnd?: number;
      takenHour?: number;
      takenWeekday?: number;
      sortBy?: AssetQueryFilter["sortBy"];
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
    currentContentTags.value = options?.contentTags?.length ? [...options.contentTags] : undefined;
    currentTakenRange.value =
      options?.takenStart !== undefined && options?.takenEnd !== undefined
        ? { start: options.takenStart, end: options.takenEnd }
        : undefined;
    currentTakenHour.value = options?.takenHour;
    currentTakenWeekday.value = options?.takenWeekday;
    currentSortBy.value = options?.sortBy;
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
    keptIds.value.clear();
    selectedIds.value = new Set();
    modalItems.value = [];
    modalTotal.value = 0;
    modalLoading.value = false;
    pager = useLibraryStore().createAssetPager(
      currentCategory.value, currentSourceRoot.value,
      currentAlbumLocalId.value, currentScoreRange.value,
      currentContentTags.value, currentTakenRange.value,
      currentSortBy.value, currentTakenHour.value,
      currentTakenWeekday.value
    );
    await loadModalPage();
  }

  // 到达页尾时复用正在预取的请求，完成后再切换到下一张。
  let pendingPage: Promise<void> | undefined;
  function loadModalPage() {
    if (!pager) return;
    if (!modalLoading.value) pendingPage = fetchModalPage(pager);
    return pendingPage;
  }

  async function fetchModalPage(request: (offset: number) => Promise<AssetPageDto>) {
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
    keptIds.value.clear();
    selectedIds.value = new Set();
    customModalTitle.value = null;
    customModalSubtitle.value = null;
    currentSourceRoot.value = undefined;
    currentAlbumLocalId.value = undefined;
    currentScoreRange.value = undefined;
    currentContentTags.value = undefined;
    currentTakenRange.value = undefined;
    currentTakenHour.value = undefined;
    currentTakenWeekday.value = undefined;
    currentSortBy.value = undefined;
  }

  function markLoaded(choice: "keep" | "trash" | "skip") {
    // 批量处理只补充未决定项，已做出的相反选择保持不变。
    for (const { id } of modalItems.value) {
      if (choice === "skip" || (!keptIds.value.has(id) && !selectedIds.value.has(id))) {
        decide(id, choice);
      }
    }
  }

  async function saveReview(slim = false) {
    if (!reviewActive.value || savingReview.value || (slim && currentCategory.value !== "livephotos")) return;
    savingReview.value = true;
    const library = useLibraryStore();
    const keep = [...keptIds.value];
    const action = slim ? "转为静态图" : `移入${useSettingsStore().trashName}`;
    let processed = 0;
    try {
      if (selectedItems.value.length) {
        const result = slim
          ? await library.slimLivePhotos(selectedItems.value)
          : await cleanSelection();
        if (!result?.deletedCount) return;
        processed = result.deletedCount;
      }
      if (keep.length) await library.markAssetsReviewed(keep, true);
      const failed = selectedItems.value.length - processed;
      library.showToast(`已保留 ${keep.length} 项，${action} ${processed} 项` +
        (failed ? `，另有 ${failed} 项处理失败` : ""));
      closeModal();
    } catch (error) {
      if (processed) closeModal();
      library.showToast(processed
        ? `已${action} ${processed} 项，保留标记保存失败`
        : `整理失败：${String(error)}`);
    } finally {
      savingReview.value = false;
    }
  }

  async function cleanSelection() {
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
    return res;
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
      swipeHasMore.value = category !== "random" && category !== "smart_recommend" && page.items.length > 0 &&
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
    const nextCount = (cur.keepCount ?? 0) + 1;
    const cooldownDays = nextCount === 1 ? 30 : nextCount === 2 ? 90 : 365;
    try {
      await library.markAssetsReviewed([cur.id], true, { deferRefresh: true });
    } catch (err) {
      library.showToast(`保存保留状态失败：${err instanceof Error ? err.message : String(err)}`);
      return;
    }
    cur.keepCount = nextCount;
    cur.reviewed = true;
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
    if (swipeFilterCategory.value === "unreviewed" || swipeFilterCategory.value === "smart_recommend") {
      swipeDeck.value = swipeDeck.value.filter((p) => p.id !== cur.id);
      if (swipeIndex.value >= swipeDeck.value.length) {
        swipeIndex.value = Math.max(0, swipeDeck.value.length - 1);
      }
    } else {
      swipeNext();
    }
    library.showToast(`已保留（${cooldownDays} 天内不再推荐）：${cur.filename}`);
  }

  async function swipeToggleLockCurrent() {
    const cur = currentSwipeAsset.value;
    if (!cur) return;
    const library = useLibraryStore();
    const settingsStore = useSettingsStore();
    const nextLocked = !cur.isLocked;
    try {
      await library.setAssetLocked(cur.id, nextLocked);
      cur.isLocked = nextLocked;
      if (nextLocked) {
        swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
        const cat = swipeFilterCategory.value;
        const shouldRemove =
          cat === "smart_recommend" ||
          cat === "unreviewed" ||
          (cat === "random" && settingsStore.settings.scanUnreviewedOnly);
        if (shouldRemove) {
          swipeDeck.value = swipeDeck.value.filter((p) => p.id !== cur.id);
          if (swipeIndex.value >= swipeDeck.value.length) {
            swipeIndex.value = Math.max(0, swipeDeck.value.length - 1);
          }
        }
        library.showToast(`已永久锁定（不再进入推荐）：${cur.filename}`);
      } else {
        library.showToast(`已取消永久锁定：${cur.filename}`);
      }
    } catch (err) {
      library.showToast(`更新锁定状态失败：${String(err)}`);
    }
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
      library.showToast(`已标记 ${cur.filename}，完成后统一移入${useSettingsStore().trashName}`);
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

  let finishingMarked = false;
  async function finishSwipeMarkedCleanup() {
    const targets = markedSwipeAssets.value;
    if (targets.length === 0 || finishingMarked) return;
    finishingMarked = true;
    try {
      const library = useLibraryStore();
      const res = await library.cleanAssets(targets, "swipe");
      if (res.deletedCount === 0) return;

      const { removedIds, retainedIds } = resolveCleanupRetention(
        targets.map((t) => t.id),
        res.failedIds,
        Boolean(res.cancelled)
      );
      if (removedIds.size === 0) return;
      swipeDeck.value = swipeDeck.value.filter((p) => !removedIds.has(p.id));
      const keptMarked = new Set(retainedIds);
      swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => !removedIds.has(id) || keptMarked.has(id));
      swipeIndex.value = Math.min(
        swipeIndex.value,
        Math.max(0, swipeDeck.value.length - 1)
      );
    } finally {
      finishingMarked = false;
    }
  }

  return {
    reviewActive,
    keptIds,
    decide,
    savingReview,
    saveReview,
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
    markLoaded,
    refreshSwipeDeck,
    swipePrev,
    swipeNext,
    swipeJumpTo,
    swipeKeepCurrent,
    swipeToggleLockCurrent,
    swipeToggleMarkCurrent,
    swipeUnmark,
    swipeClearMarked,
    swipeDeleteCurrentDirect,
    finishSwipeMarkedCleanup
  };
});
