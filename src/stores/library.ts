import { defineStore } from "pinia";
import { computed, ref, shallowRef } from "vue";
import {
  fetchAssetGroups,
  fetchAssetsPage,
  fetchCategoryAssets,
  fetchCleanupLogs,
  fetchLibraryOverview,
  fetchPhotoKitAlbumAssets,
  fetchPhotoKitAlbums,
  fetchScanProgress,
  fetchScanSources,
  fetchSmartSwipeDeck,
  invokeCancelScan,
  invokeCleanupAssets,
  invokeMarkAssetsReviewed,
  invokeReclusterGroups,
  invokeRemoveScanSource,
  invokeRescanAllSources,
  invokeRevealInFinder,
  invokeSetAssetLocked,
  invokeSetScanSourceRole,
  invokeSlimLivePhotos,
  invokeStartLocalScan,
  invokeStartPhotoKitScan,
  invokeStartVisionScoring
} from "@/api/commands";
import {
  createDemoAssetGroups,
  createDemoCategoryMap,
  createDemoOverview,
  createEmptyOverview
} from "@/api/mockData";
import { isTauriRuntime, pickLocalDirectory, tauriListen } from "@/api/tauri";
import { useCleanupStore } from "@/stores/cleanup";
import { basicTagLabels } from "@/types/media";
import { useSettingsStore } from "@/stores/settings";
import type {
  AssetGroupDto,
  AssetPageDto,
  AssetQueryFilter,
  CategoryKey,
  CleanupLogDto,
  CleanupResult,
  CullingScope,
  DesktopViewKey,
  LibraryOverview,
  MediaAssetDto,
  PhotoKitAlbumDto,
  ScanProgress,
  ScanSourceDto,
  ScanSourceRole
} from "@/types/media";
import { formatBytes } from "@/utils/format";

export const useLibraryStore = defineStore("library", () => {
  const inTauri = isTauriRuntime();
  const activeView = ref<DesktopViewKey>("workspace");
  const sortBy = ref<"size" | "count">("size");
  const cullingScope = ref<CullingScope>({
    sourceRoot: null,
    relDir: null,
    displayName: "全部摄影目录"
  });

  // 桌面原生运行时只认真实本地 SQLite 数据，绝不混入假演示数据
  const isDemoMode = ref(!inTauri);
  const overview = ref<LibraryOverview>(
    inTauri ? createEmptyOverview() : createDemoOverview()
  );
  const demoCategories = ref<Record<CategoryKey, MediaAssetDto[]>>(
    inTauri
      ? ({
          all: [],
          smart_recommend: [],
          unreviewed: [],
          random: [],
          onthisday: [],
          week: [],
          month: [],
          year: [],
          duplicates: [],
          videos: [],
          screenshots: [],
          recordings: [],
          livephotos: [],
          largevideos: [],
          utility: []
        } as Record<CategoryKey, MediaAssetDto[]>)
      : createDemoCategoryMap()
  );
  const assetGroups = shallowRef<AssetGroupDto[]>(
    inTauri ? [] : createDemoAssetGroups()
  );
  const utilityAssets = shallowRef<MediaAssetDto[]>(
    inTauri ? [] : demoCategories.value.utility
  );
  const galleryAssets = shallowRef<MediaAssetDto[]>(
    inTauri ? [] : demoCategories.value.all
  );
  const galleryTotalCount = ref<number>(
    inTauri ? 0 : demoCategories.value.all.length
  );
  const galleryFilter = ref<AssetQueryFilter>({
    mediaType: "all",
    onlyUnreviewed: false,
    search: "",
    sortBy: "date_desc",
    limit: 120,
    offset: 0
  });
  const scanSources = ref<ScanSourceDto[]>([]);
  const photoKitAlbums = ref<PhotoKitAlbumDto[]>([]);
  const cleanupLogs = ref<CleanupLogDto[]>([]);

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
    if (overview.value.photosBytes === 0 && overview.value.videosBytes === 0) {
      return 0;
    }
    return Number(((overview.value.photosBytes / total) * 100).toFixed(2));
  });

  const videoPercent = computed(() => {
    if (overview.value.photosBytes === 0 && overview.value.videosBytes === 0) {
      return 0;
    }
    return Number((100 - photoPercent.value).toFixed(2));
  });

  function showToast(msg: string) {
    toastMessage.value = msg;
    toastVisible.value = true;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastVisible.value = false;
    }, 2600);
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

  function openFolderForCulling(scope: CullingScope) {
    cullingScope.value = scope;
    activeView.value = "culling";
  }

  async function setScanSourceRole(sourceId: number, role: ScanSourceRole) {
    if (!isTauriRuntime()) return;
    try {
      await invokeSetScanSourceRole(sourceId, role);
      const target = scanSources.value.find((s) => s.id === sourceId);
      if (target) {
        target.sourceRole = role;
        if (role !== "studio" && cullingScope.value.sourceRoot === target.pathOrId) {
          cullingScope.value = {
            sourceRoot: null,
            relDir: null,
            displayName: "全部摄影目录"
          };
        }
      }
      showToast(role === "studio" ? "已标记为摄影目录" : "已标记为日常图库");
    } catch (err) {
      showToast(`切换目录角色失败：${String(err)}`);
    }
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

    await tauriListen<number>("kurobox://library-updated", async () => {
      await refreshFromBackend(true);
    });

    await tauriListen<ScanProgress>("kurobox://scan-completed", async (payload) => {
      scanProgress.value = payload;
      if (payload.sourceName === "SigLIP 2") {
        await refreshFromBackend(true);
        const cleanup = useCleanupStore();
        const semantic = useSettingsStore().semantic;
        const tags = semantic.enabled || semantic.count ? cleanup.swipeTags
          : cleanup.swipeTags.filter((tag) => tag in basicTagLabels);
        await cleanup.refreshSwipeDeck(cleanup.swipeFilterCategory, tags);
        showToast(payload.lastError || payload.stageLabel);
        return;
      }
      if (
        payload.sourceName === "OCR 文字识别包" ||
        payload.sourceName === "SigLIP 2 文本搜图" ||
        payload.sourceName === "OCR 文字索引"
      ) {
        if (payload.sourceName === "OCR 文字索引" && !payload.lastError) {
          await refreshFromBackend(true);
        }
        showToast(payload.lastError || payload.stageLabel);
        return;
      }
      if (payload.lastError) {
        showToast(`扫描中断：${payload.lastError}`);
      } else {
        await refreshFromBackend(true);
        const cleanup = useCleanupStore();
        await cleanup.refreshSwipeDeck();
        triggerCatHappy();
        showToast(
          `分析完成 · 已索引 ${overview.value.totalCount} 项媒体，发现 ${overview.value.similarGroupsCount} 组相似/重复`
        );
      }
    });

    const curProgress = await fetchScanProgress();
    if (curProgress) {
      scanProgress.value = curProgress;
    }
    await refreshFromBackend(true);
  }

  const groupsLoading = ref(false);
  const groupsError = ref(false);
  const moreGroups = computed(() =>
    !isDemoMode.value && assetGroups.value.length < overview.value.similarGroupsCount
  );

  async function loadMoreGroups() {
    if (!moreGroups.value || groupsLoading.value) return;
    const current = assetGroups.value;
    groupsLoading.value = true;
    groupsError.value = false;
    try {
      const groups = await fetchAssetGroups(null, 80, current.length);
      if (current !== assetGroups.value) return;
      const seen = new Set(current.map((g) => g.groupId));
      const next = groups.filter((g) => !seen.has(g.groupId));
      if (!next.length) {
        groupsError.value = true;
        return;
      }
      assetGroups.value = [...current, ...next];
    } catch {
      if (current === assetGroups.value) groupsError.value = true;
    } finally {
      groupsLoading.value = false;
    }
  }

  let galleryRequest = 0;
  const galleryLoading = ref(false);
  const galleryError = ref(false);

  async function loadGalleryPage(
    patch?: Partial<AssetQueryFilter>,
    append = false
  ) {
    if (patch) {
      galleryFilter.value = { ...galleryFilter.value, ...patch };
    }
    const settingsStore = useSettingsStore();

    if (isDemoMode.value || !isTauriRuntime()) {
      const f = galleryFilter.value;
      const kw = (f.search || "").trim().toLowerCase();
      let list = [...demoCategories.value.all];
      if (f.mediaType === "image") list = list.filter((i) => i.mediaType === "image");
      if (f.mediaType === "video") list = list.filter((i) => i.mediaType === "video");
      if (f.mediaType === "screenshot")
        list = list.filter((i) => (i.mediaSubtypes & 2) !== 0);
      if (f.onlyUnreviewed) list = list.filter((i) => !i.reviewed);
      if (kw) list = list.filter((i) => i.filename.toLowerCase().includes(kw));
      if (f.sortBy === "size_desc") {
        list.sort((a, b) => b.fileSize - a.fileSize);
      } else {
        list.sort((a, b) => b.takenAt - a.takenAt);
      }
      galleryAssets.value = list;
      galleryTotalCount.value = list.length;
      return;
    }

    if (append && galleryLoading.value) return;
    const request = ++galleryRequest;
    galleryLoading.value = true;
    galleryError.value = false;
    try {
      const page = await fetchAssetsPage({
        ...galleryFilter.value,
        offset: append ? galleryAssets.value.length : 0,
        largeVideoThresholdMb: settingsStore.settings.largeVideoThresholdMb
      });
      if (request !== galleryRequest) return;
      if (append) galleryAssets.value = [...galleryAssets.value, ...page.items];
      else galleryAssets.value = page.items;
      galleryTotalCount.value = page.items.length ? page.totalCount : galleryAssets.value.length;
    } catch {
      if (request !== galleryRequest) return;
      if (!append) {
        galleryAssets.value = [];
        galleryTotalCount.value = 0;
      }
      galleryError.value = true;
    } finally {
      if (request === galleryRequest) galleryLoading.value = false;
    }
  }

  async function refreshFromBackend(silent = false) {
    if (!isTauriRuntime()) {
      if (!silent) showToast("已刷新照片库状态（浏览器预览模式）");
      return;
    }

    const settingsStore = useSettingsStore();
    try {
      const [ov, sources, logs, albums] = await Promise.all([
        fetchLibraryOverview(settingsStore.settings.largeVideoThresholdMb),
        fetchScanSources(),
        fetchCleanupLogs(20),
        fetchPhotoKitAlbums().catch(() => [])
      ]);
      scanSources.value = sources;
      cleanupLogs.value = logs;
      photoKitAlbums.value = albums;
      isDemoMode.value = false;

      if (ov) {
        overview.value = ov;
      } else {
        overview.value = createEmptyOverview(
          settingsStore.settings.largeVideoThresholdMb
        );
      }

      if (overview.value.totalCount > 0) {
        const [groups, utils] = await Promise.all([
          fetchAssetGroups(null, 80),
          fetchCategoryAssets(
            "utility",
            200,
            0,
            settingsStore.settings.largeVideoThresholdMb,
            false
          )
        ]);
        groupsError.value = false;
        assetGroups.value = groups;
        utilityAssets.value = utils;
        await loadGalleryPage({ offset: 0 }, false);
      } else {
        assetGroups.value = [];
        utilityAssets.value = [];
        galleryRequest++;
        galleryLoading.value = false;
        galleryError.value = false;
        galleryAssets.value = [];
        galleryTotalCount.value = 0;
      }

      await settingsStore.refreshCapabilities();
      if (!silent) {
        const settingsStore = useSettingsStore();
        showToast(
          overview.value.totalCount > 0
            ? `已同步 · 共 ${overview.value.totalCount} 项真实媒体`
            : settingsStore.supportsSystemPhotos
              ? "数据库已同步 · 请先导入本地文件夹或连接系统相册"
              : "数据库已同步 · 请先导入本地文件夹"
        );
      }
    } catch (err) {
      showToast(`读取本地数据库失败：${String(err)}`);
    }
  }

  async function pickAndScanLocalDirectory(): Promise<boolean> {
    if (!isTauriRuntime()) {
      showToast("当前为浏览器预览模式，请运行 ./scripts/dev.sh 启动桌面端扫描真实目录");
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
        0,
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

  async function rescanAllSources(): Promise<boolean> {
    if (!isTauriRuntime()) {
      showToast("已刷新浏览器预览数据集");
      return false;
    }
    if (scanSources.value.length === 0) {
      const settingsStore = useSettingsStore();
      settingsStore.openScanSourceModal();
      showToast(
        settingsStore.supportsSystemPhotos
          ? "请先选择一个本地文件夹或连接系统照片图库"
          : "请先选择一个本地文件夹"
      );
      return false;
    }
    const settingsStore = useSettingsStore();
    try {
      scanProgress.value = await invokeRescanAllSources(
        settingsStore.settings.enableVisionAi,
        settingsStore.settings.similarityLevel
      );
      showToast(`正在增量重扫 ${scanSources.value.length} 个数据源…`);
      return true;
    } catch (err) {
      showToast(`增量重扫失败：${String(err)}`);
      return false;
    }
  }

  async function startVisionScoring(): Promise<boolean> {
    if (!isTauriRuntime()) {
      showToast("照片智能美学评分需在原生桌面端运行");
      return false;
    }
    const settingsStore = useSettingsStore();
    try {
      scanProgress.value = await invokeStartVisionScoring(
        0,
        settingsStore.settings.similarityLevel
      );
      showToast("已启动本地照片智能评分（可在顶部随时取消）");
      return true;
    } catch (err) {
      showToast(`启动美学评分失败：${String(err)}`);
      return false;
    }
  }

  async function removeScanSource(sourceId: number) {
    if (!isTauriRuntime()) return;
    const removed = scanSources.value.find((s) => s.id === sourceId);
    try {
      await invokeRemoveScanSource(sourceId);
      if (removed && cullingScope.value.sourceRoot === removed.pathOrId) {
        cullingScope.value = {
          sourceRoot: null,
          relDir: null,
          displayName: "全部摄影目录"
        };
      }
      await refreshFromBackend(true);
      const cleanup = useCleanupStore();
      await cleanup.refreshSwipeDeck();
      showToast("已移除该数据源索引（原文件保留在磁盘中）");
    } catch (err) {
      showToast(`移除数据源失败：${String(err)}`);
    }
  }

  async function reclusterWithCurrentSettings() {
    if (!isTauriRuntime()) {
      showToast("当前为浏览器预览模式");
      return;
    }
    const settingsStore = useSettingsStore();
    try {
      const groupsCount = await invokeReclusterGroups(
        settingsStore.settings.similarityLevel
      );
      await refreshFromBackend(true);
      showToast(`重新分组完成 · 共 ${groupsCount} 组相似或重复照片`);
    } catch (err) {
      showToast(`重新分组失败：${String(err)}`);
    }
  }

  async function cancelActiveScan() {
    await invokeCancelScan();
    showToast("正在取消当前扫描任务…");
  }

  function createAssetPager(
    category: CategoryKey,
    sourceRoot?: string,
    albumLocalId?: string,
    score?: { min: number; max: number },
    contentTags?: AssetQueryFilter["contentTags"],
    takenRange?: { start: number; end: number },
    sortBy?: AssetQueryFilter["sortBy"],
    takenHour?: number,
    takenWeekday?: number
  ): (offset: number, limit?: number) => Promise<AssetPageDto> {
    const settings = useSettingsStore().settings;
    const demo = isDemoMode.value || !isTauriRuntime();
    // 系统相册接口一次枚举整个相册，复用本次打开时的结果。
    let cached: MediaAssetDto[] | undefined;
    return async (offset, limit = category === "random" ? 10 : category === "smart_recommend" ? 20 : 200) => {
      if (!demo && !albumLocalId && category === "smart_recommend") {
        if (offset > 0) return { items: [], totalCount: 0 };
        const items = await fetchSmartSwipeDeck(limit, contentTags);
        return { items, totalCount: items.length };
      }
      if (demo || albumLocalId) {
        if (!cached) {
          if (!demo && albumLocalId) {
            const album = photoKitAlbums.value.find((a) => a.localId === albumLocalId);
            cached = await fetchPhotoKitAlbumAssets(albumLocalId, album?.assetCount || overview.value.totalCount);
          } else if (score) {
            cached = demoCategories.value.all.filter((item) => {
              const value = item.overallScore ?? 68;
              return item.mediaType === "image" && value >= score.min &&
                (score.max >= 100 ? value <= score.max : value < score.max);
            }).sort((a, b) => (b.overallScore ?? 0) - (a.overallScore ?? 0));
          } else if (takenRange) {
            cached = demoCategories.value.all
              .filter((item) => item.takenAt >= takenRange.start && item.takenAt < takenRange.end)
              .sort((a, b) =>
                sortBy === "size_desc"
                  ? b.fileSize - a.fileSize
                  : b.takenAt - a.takenAt
              );
          } else if (takenHour !== undefined || takenWeekday !== undefined) {
            cached = demoCategories.value.all
              .filter((item) => {
                if (item.takenAt <= 0) return false;
                const d = new Date(item.takenAt * 1000);
                if (takenHour !== undefined && d.getHours() !== takenHour) return false;
                if (takenWeekday !== undefined && (d.getDay() + 6) % 7 !== takenWeekday) return false;
                return true;
              })
              .sort((a, b) =>
                sortBy === "size_desc"
                  ? b.fileSize - a.fileSize
                  : b.takenAt - a.takenAt
              );
          } else {
            const list = demoCategories.value[category] || demoCategories.value.all;
            cached = list.filter((item) =>
              (!sourceRoot || item.sourceRoot === sourceRoot) &&
              (category !== "smart_recommend" || (!item.isLocked && !item.reviewed)) &&
              (category !== "random" || !settings.scanUnreviewedOnly || (!item.reviewed && !item.isLocked)) &&
              (category !== "unreviewed" || !item.reviewed) &&
              (!contentTags?.length || item.contentTags?.some((tag) => contentTags.includes(tag)))
            );
          }
        }
        return { items: cached.slice(offset, offset + limit), totalCount: cached.length };
      }
      return fetchAssetsPage({
        category: sourceRoot || score || takenRange || takenHour !== undefined || takenWeekday !== undefined
          ? undefined : category,
        contentTags,
        sourceRoot,
        mediaType: score ? "image" : undefined,
        scoreMin: score?.min,
        scoreMax: score?.max,
        takenStart: takenRange?.start,
        takenEnd: takenRange?.end,
        takenHour,
        takenWeekday,
        sortBy: sortBy ?? (score ? "score_desc" : category === "random" ? "random"
          : category === "videos" || category === "largevideos" ? "size_desc" : "date_desc"),
        onlyUnreviewed: category === "random" && settings.scanUnreviewedOnly,
        largeVideoThresholdMb: settings.largeVideoThresholdMb,
        limit,
        offset
      });
    };
  }

  let deferredRefreshTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleDeferredRefresh() {
    if (deferredRefreshTimer) clearTimeout(deferredRefreshTimer);
    deferredRefreshTimer = setTimeout(() => {
      deferredRefreshTimer = null;
      void refreshFromBackend(true);
    }, 1800);
  }

  async function markAssetsReviewed(
    assetIds: number[],
    reviewed: boolean,
    options?: { deferRefresh?: boolean }
  ) {
    if (assetIds.length === 0) return;
    if (!isDemoMode.value && isTauriRuntime()) {
      await invokeMarkAssetsReviewed(assetIds, reviewed);
      if (options?.deferRefresh) {
        const idSet = new Set(assetIds);
        let newlyReviewed = 0;
        let seenCount = 0;
        for (const item of galleryAssets.value) {
          if (idSet.has(item.id)) {
            seenCount += 1;
            if (reviewed && !item.reviewed) newlyReviewed += 1;
            item.reviewed = reviewed;
            if (reviewed) item.keepCount = (item.keepCount ?? 0) + 1;
          }
        }
        if (reviewed) {
          // 仅对“本次确实由未审变为已审”或“不在当前页列表中且无法判定旧状态”的项扣减
          const unseen = Math.max(0, assetIds.length - seenCount);
          const delta = newlyReviewed + unseen;
          overview.value.unreviewedTotal = Math.max(
            0,
            overview.value.unreviewedTotal - delta
          );
        }
        scheduleDeferredRefresh();
      } else {
        if (deferredRefreshTimer) {
          clearTimeout(deferredRefreshTimer);
          deferredRefreshTimer = null;
        }
        await refreshFromBackend(true);
      }
      return;
    }
    const idSet = new Set(assetIds);
    const updated = new Set<MediaAssetDto>();
    for (const key of Object.keys(demoCategories.value) as CategoryKey[]) {
      demoCategories.value[key].forEach((item) => {
        if (idSet.has(item.id) && !updated.has(item)) {
          updated.add(item);
          item.reviewed = reviewed;
          if (reviewed) item.keepCount = (item.keepCount ?? 0) + 1;
        }
      });
    }
  }

  async function setAssetLocked(assetId: number, locked: boolean) {
    if (!isDemoMode.value && isTauriRuntime()) {
      await invokeSetAssetLocked(assetId, locked);
      return;
    }
    for (const key of Object.keys(demoCategories.value) as CategoryKey[]) {
      demoCategories.value[key].forEach((item) => {
        if (item.id === assetId) item.isLocked = locked;
      });
    }
  }

  async function slimLivePhotos(targets: MediaAssetDto[]): Promise<CleanupResult> {
    if (targets.length === 0) {
      return {
        deletedCount: 0,
        freedLocalBytes: 0,
        freedCloudBytes: 0,
        failedIds: []
      };
    }
    if (!isDemoMode.value && isTauriRuntime()) {
      const res = await invokeSlimLivePhotos(targets.map((t) => t.id));
      await refreshFromBackend(true);
      if (res.deletedCount > 0) {
        triggerCatHappy();
        showToast(
          `已将 ${res.deletedCount} 张实况照片转为静态图，释放 ${formatBytes(res.freedLocalBytes)}`
        );
      } else {
        showToast("未找到可瘦身的本地配对 .mov 文件");
      }
      return res;
    }
    showToast("演示模式下已模拟 Live Photo 转静态图瘦身");
    return {
      deletedCount: targets.length,
      freedLocalBytes: Math.round(targets.length * 3.1 * 1024 * 1024),
      freedCloudBytes: 0,
      failedIds: []
    };
  }

  async function revealAssetInFinder(asset: MediaAssetDto) {
    if (!isTauriRuntime() || isDemoMode.value) {
      showToast(`演示路径：${asset.externalId}`);
      return;
    }
    if (asset.sourceType === "photokit") {
      showToast("该项来自系统“照片”图库（受 macOS 隐私沙盒保护，可在照片 App 查看）");
      return;
    }
    try {
      await invokeRevealInFinder(asset.externalId);
    } catch (err) {
      showToast(`无法在${useSettingsStore().fileManagerName}中显示：${String(err)}`);
    }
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
      if (res.deletedCount > 0) {
        await refreshFromBackend(true);
        triggerCatHappy();
        const totalFreed = res.freedLocalBytes + res.freedCloudBytes;
        const suffix =
          res.freedCloudBytes > 0
            ? `（本地 ${formatBytes(res.freedLocalBytes)} · iCloud ${formatBytes(res.freedCloudBytes)}）`
            : "";
        showToast(
          `已安全移入${useSettingsStore().trashName} ${res.deletedCount} 项，释放 ${formatBytes(totalFreed)}${suffix}`
        );
      } else if (res.cancelled) {
        showToast("已取消删除，照片保留原处");
      } else if (res.failedIds.length > 0) {
        showToast(`有 ${res.failedIds.length} 项未能移入${useSettingsStore().trashName}，请检查文件权限`);
      }
      return res;
    }

    // 纯浏览器预览模式联动扣减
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

    for (const key of Object.keys(demoCategories.value) as CategoryKey[]) {
      demoCategories.value[key] = demoCategories.value[key].filter(
        (i) => !idSet.has(i.id)
      );
    }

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
    galleryTotalCount.value = demoCategories.value.all.length;

    const ov = overview.value;
    ov.totalCount = Math.max(0, ov.totalCount - targets.length);
    ov.unreviewedTotal = Math.max(0, ov.unreviewedTotal - targets.length);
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
    galleryTotalCount.value = demoCategories.value.all.length;
    showToast("已恢复初始示例数据");
  }

  return {
    activeView,
    sortBy,
    cullingScope,
    isDemoMode,
    overview,
    assetGroups,
    utilityAssets,
    galleryAssets,
    galleryTotalCount,
    galleryFilter,
    scanSources,
    photoKitAlbums,
    cleanupLogs,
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
    openFolderForCulling,
    setScanSourceRole,
    toggleSortBy,
    initLibrary,
    galleryLoading,
    galleryError,
    groupsLoading,
    groupsError,
    moreGroups,
    loadMoreGroups,
    loadGalleryPage,
    refreshFromBackend,
    pickAndScanLocalDirectory,
    startLocalFolderScan,
    startPhotoKitLibraryScan,
    rescanAllSources,
    removeScanSource,
    reclusterWithCurrentSettings,
    cancelActiveScan,
    createAssetPager,
    markAssetsReviewed,
    setAssetLocked,
    startVisionScoring,
    slimLivePhotos,
    revealAssetInFinder,
    cleanAssets,
    resetDemoData
  };
});
