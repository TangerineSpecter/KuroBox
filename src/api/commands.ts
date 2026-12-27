import { isTauriRuntime, tauriInvoke } from "@/api/tauri";
import type {
  AppSettings, AssetGroupDto, AssetOcrTextDto, AssetPageDto, AssetQueryFilter,
  CategoryKey, CleanupLogDto, CleanupResult, CullingPageDto, CullingQueryFilter,
  CullingRunRequest, CullingRunResult, FolderNodeDto, LibraryOverview, MediaAssetDto,
  OcrIndexStatusDto, OcrModelStatusDto, PhotoKitAlbumDto, PortraitOverviewDto,
  PreferenceModelStatsDto, RejectCleanupRequest, RejectCleanupResult, ScanProgress,
  ScanSourceDto, ScanSourceRole, SearchRequest, SearchResponseDto, SemanticGraphDto,
  SystemCapabilities, TextModelStatusDto, XmpExportRequest, XmpExportResult
} from "@/types/media";

/** 非 Tauri 浏览器预览模式直接返回兜底值，消除 45 处重复运行时判断。 */
async function invokeOr<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  fallback: T | (() => T | Promise<T>)
): Promise<T> {
  if (!isTauriRuntime()) {
    return typeof fallback === "function" ? (fallback as () => T | Promise<T>)() : fallback;
  }
  return tauriInvoke<T>(cmd, args);
}

const EMPTY_OCR_INDEX: OcrIndexStatusDto = { totalImages: 0, indexedCount: 0, withTextCount: 0, pendingLocalCount: 0 };
const EMPTY_TEXT_MODEL: TextModelStatusDto = { installed: false, imageIndexReady: false, imageIndexedCount: 0, vocabSize: 0, releaseUrl: "" };
const EMPTY_OCR_MODEL: OcrModelStatusDto = { required: false, installed: true, releaseUrl: "" };

export const fetchLibraryOverview = (largeVideoThresholdMb = 300) =>
  invokeOr<LibraryOverview | null>("get_library_overview", { largeVideoThresholdMb }, null);

export const fetchCategoryAssets = (
  category: CategoryKey, limit = 120, offset = 0, largeVideoThresholdMb = 300, onlyUnreviewed = true
) => invokeOr<MediaAssetDto[]>("get_category_assets", { category, limit, offset, largeVideoThresholdMb, onlyUnreviewed }, []);

export const fetchAssetsPage = (filter: AssetQueryFilter) =>
  invokeOr<AssetPageDto>("query_assets", { filter }, { items: [], totalCount: 0 });

export const fetchAssetGroups = (groupType?: string | null, limit = 80, offset = 0) =>
  invokeOr<AssetGroupDto[]>("get_asset_groups", { groupType: groupType ?? null, offset, limit }, []);

export const invokeStartLocalScan = (path: string, enableVisionAi: boolean, similarityLevel: string) =>
  tauriInvoke<ScanProgress>("start_local_scan", { path, enableVisionAi, similarityLevel });

/** 启动系统“照片”图库扫描；`limit = 0` 表示全量枚举不设上限。 */
export const invokeStartPhotoKitScan = (limit: number, enableVisionAi: boolean, similarityLevel: string) =>
  tauriInvoke<ScanProgress>("start_photokit_scan", { limit, enableVisionAi, similarityLevel });

export const invokeRescanAllSources = (enableVisionAi: boolean, similarityLevel: string) =>
  tauriInvoke<ScanProgress>("rescan_all_sources", { enableVisionAi, similarityLevel });

export const invokeStartVisionScoring = (maxCount = 0, similarityLevel = "standard") =>
  tauriInvoke<ScanProgress>("start_vision_scoring", { maxCount, similarityLevel });

export const invokeCancelScan = () => invokeOr<void>("cancel_scan", undefined, undefined);
export const fetchScanProgress = () => invokeOr<ScanProgress | null>("get_scan_progress", undefined, null);
export const fetchScanSources = () => invokeOr<ScanSourceDto[]>("list_scan_sources", undefined, []);
export const invokeRemoveScanSource = (sourceId: number) => invokeOr<void>("remove_scan_source", { sourceId }, undefined);
export const invokeRequestPhotoKitPermission = () => invokeOr<number>("request_photokit_permission", undefined, -1);
export const invokeReclusterGroups = (similarityLevel: string) => invokeOr<number>("recluster_groups", { similarityLevel }, 0);

export const invokeCleanupAssets = (assetIds: number[], category: string) =>
  tauriInvoke<CleanupResult>("cleanup_assets", { assetIds, category });

export const invokeSlimLivePhotos = (assetIds: number[]) =>
  tauriInvoke<CleanupResult>("slim_live_photos", { assetIds });

export const invokeMarkAssetsReviewed = (assetIds: number[], reviewed: boolean) =>
  invokeOr<number>("mark_assets_reviewed", { assetIds, reviewed }, assetIds.length);

export const fetchSmartSwipeDeck = (limit = 20, contentTags?: string[]) =>
  invokeOr<MediaAssetDto[]>("get_smart_swipe_deck", { limit, contentTags: contentTags?.length ? contentTags : null }, []);

export const invokeSetAssetLocked = (assetId: number, locked: boolean) =>
  invokeOr<void>("set_asset_locked", { assetId, locked }, undefined);

export const fetchPreferenceModelStats = () =>
  invokeOr<PreferenceModelStatsDto | null>("get_preference_model_stats", undefined, null);

export const invokeResetPreferenceModel = () => invokeOr<void>("reset_preference_model", undefined, undefined);
export const invokeRevealInFinder = (path: string) => invokeOr<void>("reveal_in_finder", { path }, undefined);
export const fetchCleanupLogs = (limit = 20) => invokeOr<CleanupLogDto[]>("get_cleanup_logs", { limit }, []);
export const fetchPhotoKitAlbums = () => invokeOr<PhotoKitAlbumDto[]>("get_photokit_albums", undefined, []);
export const fetchPhotoKitAlbumAssets = (albumLocalId: string, limit = 500) =>
  invokeOr<MediaAssetDto[]>("get_photokit_album_assets", { albumLocalId, limit }, []);

export const fetchAppSettings = () => invokeOr<AppSettings | null>("get_app_settings", undefined, null);
export const persistAppSettings = (settings: AppSettings) => invokeOr<AppSettings>("save_app_settings", { settings }, settings);

export const fetchSystemCapabilities = () =>
  invokeOr<SystemCapabilities>("get_system_capabilities", undefined, {
    bridge: { bridgeVersion: "web-preview", osVersion: "macOS (浏览器预览)", supportsAestheticsV15: true, supportsFoundationModels: false, photoKitAuthStatus: -1 },
    thumbCacheDir: "（桌面端运行时自动初始化）",
    arch: "arm64",
    os: "macos"
  });

export const previewAlbumDeletion = (albumLocalId: string) =>
  tauriInvoke<string[]>("preview_album_deletion", { albumLocalId });

export const deletePhotoKitAlbum = (album: PhotoKitAlbumDto, assetIds: string[] | null) =>
  tauriInvoke<string | null>("delete_photokit_album", { albumLocalId: album.localId, title: album.title, assetIds });

export const fetchSemanticGraphOverview = (options?: {
  samplePerConcept?: number; maxPhotos?: number; onlyUnreviewed?: boolean; demoAssets?: MediaAssetDto[];
}) =>
  invokeOr<SemanticGraphDto>(
    "semantic_graph_overview",
    { samplePerConcept: options?.samplePerConcept, maxPhotos: options?.maxPhotos, onlyUnreviewed: options?.onlyUnreviewed },
    async () => (await import("@/api/mockGraph")).buildDemoOverviewGraph(options?.demoAssets ?? [], options?.samplePerConcept ?? 2, options?.maxPhotos ?? 48, options?.onlyUnreviewed ?? false)
  );

export const fetchSemanticGraphTopic = (
  tag: string,
  options?: { limit?: number; minSimilarity?: number; onlyUnreviewed?: boolean; demoAssets?: MediaAssetDto[] }
) =>
  invokeOr<SemanticGraphDto>(
    "semantic_graph_topic",
    { tag, limit: options?.limit, minSimilarity: options?.minSimilarity, onlyUnreviewed: options?.onlyUnreviewed },
    async () => (await import("@/api/mockGraph")).buildDemoTopicGraph(options?.demoAssets ?? [], tag, options?.limit ?? 60, options?.minSimilarity ?? 0.76, options?.onlyUnreviewed ?? false)
  );

export const fetchSemanticGraphPhoto = (
  assetId: number,
  options?: { depth?: number; limit?: number; minSimilarity?: number; includeConcepts?: boolean; demoAssets?: MediaAssetDto[] }
) =>
  invokeOr<SemanticGraphDto>(
    "semantic_graph_photo",
    { assetId, depth: options?.depth, limit: options?.limit, minSimilarity: options?.minSimilarity, includeConcepts: options?.includeConcepts },
    async () => (await import("@/api/mockGraph")).buildDemoPhotoGraph(options?.demoAssets ?? [], assetId, options?.depth ?? 2, options?.limit ?? 56, options?.minSimilarity ?? 0.72, options?.includeConcepts ?? true)
  );

export const fetchSemanticRandomSeed = (options?: { onlyUnreviewed?: boolean; demoAssets?: MediaAssetDto[] }) =>
  invokeOr<number | null>("semantic_graph_random_seed", { onlyUnreviewed: options?.onlyUnreviewed }, () => {
    const candidates = (options?.demoAssets ?? []).filter((a) => a.mediaType === "image" && (!options?.onlyUnreviewed || !a.reviewed));
    return candidates.length ? candidates[Math.floor(Math.random() * candidates.length)].id : null;
  });

export const invokeHybridSearch = (request: SearchRequest) =>
  invokeOr<SearchResponseDto>("hybrid_search_assets", { request }, {
    query: request.query, mode: request.mode ?? "hybrid", hits: [], total: 0, elapsedMs: 1,
    parsedFilters: [], semanticAvailable: false, semanticUsed: false, ocrIndexedCount: 0, ocrTotalImages: 0
  });

export const fetchOcrIndexStatus = () => invokeOr<OcrIndexStatusDto>("get_ocr_index_status", undefined, EMPTY_OCR_INDEX);
export const invokeStartOcrBackfill = (screenshotsOnly = false) => invokeOr<OcrIndexStatusDto>("start_ocr_backfill", { screenshotsOnly }, EMPTY_OCR_INDEX);
export const fetchAssetOcrText = (assetId: number, forceRefresh = false) =>
  invokeOr<AssetOcrTextDto>("get_asset_ocr_text", { assetId, forceRefresh }, { assetId, text: null, status: 2, freshlyRecognized: false });

export const fetchSemanticTextStatus = () => invokeOr<TextModelStatusDto>("semantic_text_status", undefined, EMPTY_TEXT_MODEL);
export const invokeManageSemanticText = (action: "download" | "import" | "remove", directory?: string) =>
  invokeOr<TextModelStatusDto>("manage_semantic_text", { action, directory: directory ?? null }, EMPTY_TEXT_MODEL);

export const fetchOcrModelStatus = () => invokeOr<OcrModelStatusDto>("ocr_model_status", undefined, EMPTY_OCR_MODEL);
export const invokeManageOcrModel = (action: "download" | "import" | "remove", directory?: string) =>
  invokeOr<OcrModelStatusDto>("manage_ocr_model", { action, directory: directory ?? null }, EMPTY_OCR_MODEL);

export const invokeSetScanSourceRole = (sourceId: number, role: ScanSourceRole) =>
  invokeOr<void>("set_scan_source_role", { sourceId, role }, undefined);

export const fetchFolderNodes = (roleFilter?: "all" | ScanSourceRole) =>
  invokeOr<FolderNodeDto[]>("list_folder_nodes", { roleFilter: roleFilter ?? "all" }, []);

export const invokeRunFolderCulling = (request: CullingRunRequest) =>
  invokeOr<CullingRunResult>("run_folder_culling", { request }, {
    processedCount: 0, star5Count: 0, star4Count: 0, rejectCount: 0, skippedCloudCount: 0, elapsedMs: 0
  });

export const fetchCullingAssets = (filter: CullingQueryFilter) =>
  invokeOr<CullingPageDto>("query_culling_assets", { filter }, {
    items: [], totalCount: 0,
    summary: {
      totalCount: 0, rawCount: 0, culledCount: 0, picksCount: 0, rejectsCount: 0, rejectBytes: 0,
      star5Count: 0, star4Count: 0, star3Count: 0, star2Count: 0, star1Count: 0, unratedCount: 0,
      portraitCount: 0, landscapeCount: 0, animalCount: 0, nightCount: 0, otherThemeCount: 0
    }
  });

export const invokeUpdateAssetCulling = (
  assetIds: number[],
  patch: { userRating?: number | null; pickFlag?: number | null; photoTheme?: string | null }
) =>
  invokeOr<number>("update_asset_culling", {
    assetIds, userRating: patch.userRating ?? null, pickFlag: patch.pickFlag ?? null, photoTheme: patch.photoTheme ?? null
  }, assetIds.length);

export const invokeExportCullingXmp = (request: XmpExportRequest) =>
  invokeOr<XmpExportResult>("export_culling_xmp", { request }, { exportedCount: 0, skippedCount: 0, failedCount: 0 });

export const invokeCleanupCullingRejects = (request: RejectCleanupRequest) =>
  invokeOr<RejectCleanupResult>("cleanup_culling_rejects", { request }, { deletedCount: 0, pairedExtraCount: 0, freedBytes: 0, failedIds: [] });

export const invokeRenamePerson = (personId: number, name: string) =>
  invokeOr<void>("rename_person", { personId, name }, undefined);

export const invokeMergePersons = (sourcePersonId: number, targetPersonId: number) =>
  invokeOr<void>("merge_persons", { sourcePersonId, targetPersonId }, undefined);

export const fetchPortraitOverview = (options?: {
  personId?: number | null; onlyStar4plus?: boolean; onlyRaw?: boolean; onlyClosedEye?: boolean; limit?: number;
}) =>
  invokeOr<PortraitOverviewDto>("get_portrait_overview", {
    personId: options?.personId ?? null, onlyStar4plus: options?.onlyStar4plus ?? false,
    onlyRaw: options?.onlyRaw ?? false, onlyClosedEye: options?.onlyClosedEye ?? false, limit: options?.limit ?? 120
  }, { totalPortraitCount: 0, rawPortraitCount: 0, star4plusPortraitCount: 0, closedEyeCount: 0, persons: [], recentPortraits: [] });
