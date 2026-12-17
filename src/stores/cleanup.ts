import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useLibraryStore } from "@/stores/library";
import type { CategoryKey, MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

export const CATEGORY_META: Record<
  CategoryKey,
  { title: string; subtitle: string }
> = {
  random: { title: "随机整理", subtitle: "每次抽取最多 10 项快速筛选" },
  onthisday: { title: "往年今日", subtitle: "回顾历年今日拍摄的照片" },
  week: { title: "本周新增", subtitle: "整理本周新拍摄或保存的媒体" },
  month: { title: "本月新增", subtitle: "整理本月尚未归档的媒体" },
  year: { title: "本年新增", subtitle: "整理本年度累计未整理项" },
  duplicates: { title: "完全重复", subtitle: "BLAKE3 / 特征校验完全一致的重复项" },
  videos: { title: "视频整理", subtitle: "按体积排行快速清理冗余视频" },
  screenshots: { title: "截图整理", subtitle: "系统截图 · 建议定期清理" },
  recordings: { title: "屏幕录制", subtitle: "系统录屏文件通常占用较大空间" },
  livephotos: { title: "Live Photos", subtitle: "包含动态片段的实况照片" },
  largevideos: { title: "大视频", subtitle: "单项超过阈值的超清视频" },
  utility: { title: "废片与低价值内容", subtitle: "过期凭证、二维码与失焦模糊项" },
  all: { title: "全部照片与视频", subtitle: "当前索引的全部媒体" }
};

export const useCleanupStore = defineStore("cleanup", () => {
  const modalOpen = ref(false);
  const currentCategory = ref<CategoryKey>("random");
  const modalItems = ref<MediaAssetDto[]>([]);
  const modalLoading = ref(false);
  const selectedIds = ref<Set<number>>(new Set());

  // 划一划（Swipe Triage）状态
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
    const clamped = Math.max(0, Math.min(swipeIndex.value, swipeDeck.value.length - 1));
    return swipeDeck.value[clamped] || null;
  });

  const markedSwipeAssets = computed(() =>
    swipeDeck.value.filter((p) => swipeMarkedIds.value.includes(p.id))
  );

  const markedSwipeBytes = computed(() =>
    markedSwipeAssets.value.reduce((acc, p) => acc + p.fileSize, 0)
  );

  async function openCategoryModal(category: CategoryKey) {
    const library = useLibraryStore();
    currentCategory.value = category;
    selectedIds.value = new Set();
    modalOpen.value = true;
    modalLoading.value = true;
    try {
      modalItems.value = await library.loadCategoryAssets(category);
    } finally {
      modalLoading.value = false;
    }
  }

  function closeModal() {
    modalOpen.value = false;
    selectedIds.value = new Set();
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

    await library.cleanAssets(targets, currentCategory.value);
    const removedSet = new Set(targets.map((t) => t.id));
    swipeDeck.value = swipeDeck.value.filter((p) => !removedSet.has(p.id));
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => !removedSet.has(id));
    closeModal();
  }

  async function refreshSwipeDeck() {
    const library = useLibraryStore();
    const list = await library.loadCategoryAssets("all");
    swipeDeck.value = list.slice(0, 80);
    swipeIndex.value = 0;
    swipeMarkedIds.value = [];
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
    swipeMarkedIds.value = [];
    library.showToast("已清空所有待删标记");
  }

  async function swipeDeleteCurrentDirect() {
    const cur = currentSwipeAsset.value;
    if (!cur) return;
    const library = useLibraryStore();
    await library.cleanAssets([cur], "swipe");
    swipeDeck.value = swipeDeck.value.filter((p) => p.id !== cur.id);
    swipeMarkedIds.value = swipeMarkedIds.value.filter((id) => id !== cur.id);
    if (swipeIndex.value >= swipeDeck.value.length) {
      swipeIndex.value = Math.max(0, swipeDeck.value.length - 1);
    }
  }

  async function finishSwipeMarkedCleanup() {
    const targets = markedSwipeAssets.value;
    if (targets.length === 0) return;
    const library = useLibraryStore();
    const totalBytes = markedSwipeBytes.value;
    await library.cleanAssets(targets, "swipe");
    const removedSet = new Set(targets.map((t) => t.id));
    swipeDeck.value = swipeDeck.value.filter((p) => !removedSet.has(p.id));
    swipeMarkedIds.value = [];
    swipeIndex.value = Math.min(
      swipeIndex.value,
      Math.max(0, swipeDeck.value.length - 1)
    );
    library.showToast(
      `完成整理！已清理 ${targets.length} 张照片，释放 ${formatBytes(totalBytes)}`
    );
  }

  return {
    modalOpen,
    currentCategory,
    modalItems,
    modalLoading,
    selectedIds,
    selectedItems,
    selectedLocalBytes,
    selectedCloudBytes,
    selectedTotalBytes,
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
    refreshSwipeDeck,
    swipePrev,
    swipeNext,
    swipeJumpTo,
    swipeToggleMarkCurrent,
    swipeUnmark,
    swipeClearMarked,
    swipeDeleteCurrentDirect,
    finishSwipeMarkedCleanup
  };
});
