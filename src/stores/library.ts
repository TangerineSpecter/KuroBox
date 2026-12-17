import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  fetchAssetGroups,
  fetchCategoryAssets,
  fetchLibraryOverview,
  fetchScanProgress,
  fetchScanSources,
  invokeCancelScan,
  invokeCleanupAssets,
  invokeStartLocalScan,
  invokeStartPhotoKitScan
} from "@/api/commands";
import {
  createDemoAssetGroups,
  createDemoCategoryMap,
  createDemoOverview
} from "@/api/mockData";
import { isTauriRuntime, pickLocalDirectory, tauriListen } from "@/api/tauri";
import { useSettingsStore } from "@/stores/settings";
import type {
  AssetGroupDto,
  CategoryKey,
  CleanupResult,
  DesktopViewKey,
  LibraryOverview,
  MediaAssetDto,
  ScanProgress,
  ScanSourceDto
} from "@/types/media";
import { formatBytes } from "@/utils/format";

export const useLibraryStore = defineStore("library", () => {
  const activeView = ref<DesktopViewKey>("workspace");
  const sortBy = ref<"size" | "count">("size");

  const isDemoMode = ref(true);
  const overview = ref<LibraryOverview>(createDemoOverview());
  const demoCategories = ref<Record<CategoryKey, MediaAssetDto[]>>(
    createDemoCategoryMap()
  );
  const assetGroups = ref<AssetGroupDto[]>(createDemoAssetGroups());
  const utilityAssets = ref<MediaAssetDto[]>(demoCategories.value.utility);
  const galleryAssets = ref<MediaAssetDto[]>(demoCategories.value.all);
  const scanSources = ref<ScanSourceDto[]>([]);

  const scanProgress = ref<ScanProgress>({
    isRunning: false,
    stage: 0,
    stageLabel: "就绪",
    sourceName: "",
    processed: 0,
    total: 0,
    duplicatesFound: 0,
    similarGroupsFound: 0,
    lastError: null
  });

  const catHappy = ref(false);
  const toastMessage = ref("");
  const toastVisible = ref(false);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let happyTimer: ReturnType<typeof setTimeout> | null = null;

  const sortedUsageItems = computed(() => {
    return [...overview.value.usageItems].sort((a, b) =>
      sortBy.value === "size" ? b.sizeBytes - a.sizeBytes : b.count - a.count
    );
  });

  const photoPercent = computed(() => {
    const total = Math.max(
      1,
      overview.value.photosBytes + overview.value.videosBytes
    );
    return Number(((overview.value.photosBytes / total) * 100).toFixed(2));
  });

  const videoPercent = computed(() => {
    return Number((100 - photoPercent.value).toFixed(2));
  });

  function showToast(msg: string) {
    toastMessage.value = msg;
    toastVisible.value = true;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastVisible.value = false;
    }, 2400);
  }

  function triggerCatHappy() {
    catHappy.value = true;
    if (happyTimer) clearTimeout(happyTimer);
    happyTimer = setTimeout(() => {
      catHappy.value = false;
    }, 2600);
  }

  function setActiveView(view: DesktopViewKey) {
    activeView.value = view;
  }

  function toggleSortBy() {
    sortBy.value = sortBy.value === "size" ? "count" : "size";
  }

  async function initLibrary() {
    if (!isTauriRuntime()) {
      return;
    }

    await tauriListen<ScanProgress>("kurobox://scan-progress", (payload) => {
      scanProgress.value = payload;
    });

    await tauriListen<ScanProgress>("kurobox://scan-completed", async (payload) => {
      scanProgress.value = payload;
      if (payload.lastError) {
        showToast(`扫描中断：${payload.lastError}`);
      } else {
        await refreshFromBackend();
        triggerCatHappy();
        showToast(
          `扫描完成 · 共索引 ${overview.value.totalCount} 项媒体，发现 ${payload.similarGroupsFound} 组相似/重复`
        );
      }
    });

    const curProgress = await fetchScanProgress();
    if (curProgress) {
      scanProgress.value = curProgress;
    }
    await refreshFromBackend();
  }

  async function refreshFromBackend() {
    if (!isTauriRuntime()) {
      showToast("已刷新照片库状态（当前为演示数据集）");
      return;
    }

    const settingsStore = useSettingsStore();
    try {
      const [ov, sources] = await Promise.all([
        fetchLibraryOverview(settingsStore.settings.largeVideoThresholdMb),
        fetchScanSources()
      ]);
      scanSources.value = sources;

      if (ov && ov.hasRealData) {
        isDemoMode.value = false;
        overview.value = ov;
        const [groups, utils, all] = await Promise.all([
          fetchAssetGroups(null, 80),
          fetchCategoryAssets("utility", 150, 0, settingsStore.settings.largeVideoThresholdMb),
          fetchCategoryAssets("all", 300, 0, settingsStore.settings.largeVideoThresholdMb)
        ]);
        assetGroups.value = groups;
        utilityAssets.value = utils;
        galleryAssets.value = all;
      }
    } catch (err) {
      showToast(`读取本地数据库失败：${String(err)}`);
    }
  }

  async function pickAndScanLocalDirectory(): Promise<boolean> {
    if (!isTauriRuntime()) {
      showToast("当前为纯浏览器预览模式，请通过 ./scripts/dev.sh 启动 macOS 桌面端扫描真实目录");
      return false;
    }
    const dirPath = await pickLocalDirectory();
    if (!dirPath) return false;
    return startLocalFolderScan(dirPath);
  }

  async function startLocalFolderScan(dirPath: string): Promise<boolean> {
    const settingsStore = useSettingsStore();
    try {
      scanProgress.value = await invokeStartLocalScan(
        dirPath,
        settingsStore.settings.enableVisionAi,
        settingsStore.settings.similarityLevel
      );
      showToast(`开始扫描目录：${dirPath}`);
      return true;
    } catch (err) {
      showToast(`启动扫描失败：${String(err)}`);
      return false;
    }
  }

  async function startPhotoKitLibraryScan(): Promise<boolean> {
    if (!isTauriRuntime()) {
      showToast("系统“照片”图库接入需在 macOS 原生桌面端运行");
      return false;
    }
    const settingsStore = useSettingsStore();
    try {
      scanProgress.value = await invokeStartPhotoKitScan(
        10000,
        settingsStore.settings.enableVisionAi,
        settingsStore.settings.similarityLevel
      );
      showToast("正在连接系统“照片”图库（零原图下载模式）");
      return true;
    } catch (err) {
      showToast(`连接系统相册失败：${String(err)}`);
      return false;
    }
  }

  async function cancelActiveScan() {
    await invokeCancelScan();
    showToast("正在取消当前扫描任务…");
  }

  async function loadCategoryAssets(category: CategoryKey): Promise<MediaAssetDto[]> {
    if (isDemoMode.value || !isTauriRuntime()) {
      return demoCategories.value[category] || [];
    }
    const settingsStore = useSettingsStore();
    return fetchCategoryAssets(
      category,
      200,
      0,
      settingsStore.settings.largeVideoThresholdMb
    );
  }

  async function cleanAssets(
    targets: MediaAssetDto[],
    category: CategoryKey | string
  ): Promise<CleanupResult> {
    if (targets.length === 0) {
      return {
        deletedCount: 0,
        freedLocalBytes: 0,
        freedCloudBytes: 0,
        failedIds: []
      };
    }

    if (!isDemoMode.value && isTauriRuntime()) {
      const ids = targets.map((t) => t.id);
      const res = await invokeCleanupAssets(ids, String(category));
      await refreshFromBackend();
      if (res.deletedCount > 0) {
        triggerCatHappy();
        const totalFreed = res.freedLocalBytes + res.freedCloudBytes;
        const suffix =
          res.freedCloudBytes > 0
            ? `（本地 ${formatBytes(res.freedLocalBytes)} · iCloud ${formatBytes(res.freedCloudBytes)}）`
            : "";
        showToast(`已安全移入废纸篓 ${res.deletedCount} 项，释放 ${formatBytes(totalFreed)}${suffix}`);
      }
      return res;
    }

    // Demo 模式实时联动扣减，保持与设计稿一致的丝滑体验
    const idSet = new Set(targets.map((t) => t.id));
    let freedLocal = 0;
    let freedPhotosBytes = 0;
    let freedPhotosCount = 0;
    let freedVideosBytes = 0;
    let freedVideosCount = 0;

    for (const item of targets) {
      freedLocal += item.fileSize;
      if (item.mediaType === "video") {
        freedVideosBytes += item.fileSize;
        freedVideosCount += 1;
      } else {
        freedPhotosBytes += item.fileSize;
        freedPhotosCount += 1;
      }
    }

    // 更新演示分类集合
    for (const key of Object.keys(demoCategories.value) as CategoryKey[]) {
      demoCategories.value[key] = demoCategories.value[key].filter(
        (i) => !idSet.has(i.id)
      );
    }

    // 更新演示分组与画廊
    assetGroups.value = assetGroups.value
      .map((g) => ({
        ...g,
        members: g.members.filter((m) => !idSet.has(m.asset.id))
      }))
      .filter((g) => g.members.length >= 2)
      .map((g) => ({
        ...g,
        reclaimableBytes: g.members
          .filter((m) => !m.isRecommended)
          .reduce((acc, m) => acc + m.asset.fileSize, 0)
      }));
    utilityAssets.value = demoCategories.value.utility;
    galleryAssets.value = demoCategories.value.all;

    // 同步扣减概览统计
    const ov = overview.value;
    ov.totalCount = Math.max(0, ov.totalCount - targets.length);
    ov.totalBytes = Math.max(0, ov.totalBytes - freedLocal);
    ov.localBytes = Math.max(0, ov.localBytes - freedLocal);
    ov.photosCount = Math.max(0, ov.photosCount - freedPhotosCount);
    ov.photosBytes = Math.max(0, ov.photosBytes - freedPhotosBytes);
    ov.videosCount = Math.max(0, ov.videosCount - freedVideosCount);
    ov.videosBytes = Math.max(0, ov.videosBytes - freedVideosBytes);
    ov.freedTotalBytes += freedLocal;

    if (category === "onthisday") {
      ov.onThisDayCount = Math.max(0, ov.onThisDayCount - targets.length);
    } else if (category === "week") {
      ov.weekBucket.pending = Math.max(0, ov.weekBucket.pending - targets.length);
      ov.weekBucket.total = Math.max(0, ov.weekBucket.total - targets.length);
    } else if (category === "month") {
      ov.monthBucket.pending = Math.max(0, ov.monthBucket.pending - targets.length);
      ov.monthBucket.total = Math.max(0, ov.monthBucket.total - targets.length);
    } else if (category === "year") {
      ov.yearBucket.pending = Math.max(0, ov.yearBucket.pending - targets.length);
      ov.yearBucket.total = Math.max(0, ov.yearBucket.total - targets.length);
    } else if (category === "duplicates") {
      ov.duplicatesCount = Math.max(0, ov.duplicatesCount - targets.length);
      ov.duplicatesBytes = Math.max(0, ov.duplicatesBytes - freedLocal);
    } else if (category === "recordings") {
      ov.recordingsCount = Math.max(0, ov.recordingsCount - targets.length);
      ov.recordingsBytes = Math.max(0, ov.recordingsBytes - freedLocal);
    }

    const usageMatch = ov.usageItems.find((u) => u.id === category);
    if (usageMatch) {
      usageMatch.count = Math.max(0, usageMatch.count - targets.length);
      usageMatch.sizeBytes = Math.max(0, usageMatch.sizeBytes - freedLocal);
    }
    if (category === "screenshots") {
      ov.screenshotsCount = Math.max(0, ov.screenshotsCount - targets.length);
      ov.screenshotsBytes = Math.max(0, ov.screenshotsBytes - freedLocal);
    }
    if (category === "livephotos") {
      ov.livePhotosCount = Math.max(0, ov.livePhotosCount - targets.length);
      ov.livePhotosBytes = Math.max(0, ov.livePhotosBytes - freedLocal);
    }

    ov.similarGroupsCount = assetGroups.value.length;
    ov.utilityCount = utilityAssets.value.length;

    triggerCatHappy();
    showToast(`已清理 ${targets.length} 项，释放 ${formatBytes(freedLocal)}`);
    return {
      deletedCount: targets.length,
      freedLocalBytes: freedLocal,
      freedCloudBytes: 0,
      failedIds: []
    };
  }

  function resetDemoData() {
    isDemoMode.value = true;
    overview.value = createDemoOverview();
    demoCategories.value = createDemoCategoryMap();
    assetGroups.value = createDemoAssetGroups();
    utilityAssets.value = demoCategories.value.utility;
    galleryAssets.value = demoCategories.value.all;
    showToast("已恢复初始示例数据");
  }

  return {
    activeView,
    sortBy,
    isDemoMode,
    overview,
    assetGroups,
    utilityAssets,
    galleryAssets,
    scanSources,
    scanProgress,
    catHappy,
    toastMessage,
    toastVisible,
    sortedUsageItems,
    photoPercent,
    videoPercent,
    showToast,
    triggerCatHappy,
    setActiveView,
    toggleSortBy,
    initLibrary,
    refreshFromBackend,
    pickAndScanLocalDirectory,
    startLocalFolderScan,
    startPhotoKitLibraryScan,
    cancelActiveScan,
    loadCategoryAssets,
    cleanAssets,
    resetDemoData
  };
});
