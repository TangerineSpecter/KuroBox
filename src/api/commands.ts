import { isTauriRuntime, tauriInvoke } from "@/api/tauri";
import type {
  AppSettings,
  AssetGroupDto,
  AssetOcrTextDto,
  AssetPageDto,
  AssetQueryFilter,
  CategoryKey,
  CleanupLogDto,
  CleanupResult,
  LibraryOverview,
  MediaAssetDto,
  OcrIndexStatusDto,
  OcrModelStatusDto,
  PhotoKitAlbumDto,
  PreferenceModelStatsDto,
  ScanProgress,
  ScanSourceDto,
  SearchRequest,
  SearchResponseDto,
  SemanticGraphDto,
  SystemCapabilities,
  TextModelStatusDto
} from "@/types/media";
import {
  buildDemoOverviewGraph,
  buildDemoPhotoGraph,
  buildDemoTopicGraph
} from "@/api/mockGraph";

export async function fetchLibraryOverview(
  largeVideoThresholdMb = 300
): Promise<LibraryOverview | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<LibraryOverview>("get_library_overview", {
    largeVideoThresholdMb
  });
}

export async function fetchCategoryAssets(
  category: CategoryKey,
  limit = 120,
  offset = 0,
  largeVideoThresholdMb = 300,
  onlyUnreviewed = true
): Promise<MediaAssetDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<MediaAssetDto[]>("get_category_assets", {
    category,
    limit,
    offset,
    largeVideoThresholdMb,
    onlyUnreviewed
  });
}

export async function fetchAssetsPage(
  filter: AssetQueryFilter
): Promise<AssetPageDto> {
  if (!isTauriRuntime()) return { items: [], totalCount: 0 };
  return tauriInvoke<AssetPageDto>("query_assets", { filter });
}

export async function fetchAssetGroups(
  groupType?: string | null,
  limit = 80,
  offset = 0
): Promise<AssetGroupDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<AssetGroupDto[]>("get_asset_groups", {
    groupType: groupType ?? null,
    offset,
    limit
  });
}

export async function invokeStartLocalScan(
  path: string,
  enableVisionAi: boolean,
  similarityLevel: string
): Promise<ScanProgress> {
  return tauriInvoke<ScanProgress>("start_local_scan", {
    path,
    enableVisionAi,
    similarityLevel
  });
}

/** 启动系统“照片”图库扫描；`limit = 0` 表示全量枚举不设上限。 */
export async function invokeStartPhotoKitScan(
  limit: number,
  enableVisionAi: boolean,
  similarityLevel: string
): Promise<ScanProgress> {
  return tauriInvoke<ScanProgress>("start_photokit_scan", {
    limit,
    enableVisionAi,
    similarityLevel
  });
}

export async function invokeRescanAllSources(
  enableVisionAi: boolean,
  similarityLevel: string
): Promise<ScanProgress> {
  return tauriInvoke<ScanProgress>("rescan_all_sources", {
    enableVisionAi,
    similarityLevel
  });
}

export async function invokeStartVisionScoring(
  maxCount = 0,
  similarityLevel = "standard"
): Promise<ScanProgress> {
  return tauriInvoke<ScanProgress>("start_vision_scoring", {
    maxCount,
    similarityLevel
  });
}

export async function invokeCancelScan(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("cancel_scan");
}

export async function fetchScanProgress(): Promise<ScanProgress | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<ScanProgress>("get_scan_progress");
}

export async function fetchScanSources(): Promise<ScanSourceDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<ScanSourceDto[]>("list_scan_sources");
}

export async function invokeRemoveScanSource(sourceId: number): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("remove_scan_source", { sourceId });
}

export async function invokeRequestPhotoKitPermission(): Promise<number> {
  if (!isTauriRuntime()) return -1;
  return tauriInvoke<number>("request_photokit_permission");
}

export async function invokeReclusterGroups(
  similarityLevel: string
): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return tauriInvoke<number>("recluster_groups", { similarityLevel });
}

export async function invokeCleanupAssets(
  assetIds: number[],
  category: string
): Promise<CleanupResult> {
  return tauriInvoke<CleanupResult>("cleanup_assets", {
    assetIds,
    category
  });
}

export async function invokeSlimLivePhotos(
  assetIds: number[]
): Promise<CleanupResult> {
  return tauriInvoke<CleanupResult>("slim_live_photos", { assetIds });
}

export async function invokeMarkAssetsReviewed(
  assetIds: number[],
  reviewed: boolean
): Promise<number> {
  if (!isTauriRuntime()) return assetIds.length;
  return tauriInvoke<number>("mark_assets_reviewed", { assetIds, reviewed });
}

export async function fetchSmartSwipeDeck(
  limit = 20,
  contentTags?: string[]
): Promise<MediaAssetDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<MediaAssetDto[]>("get_smart_swipe_deck", {
    limit,
    contentTags: contentTags?.length ? contentTags : null
  });
}

export async function invokeSetAssetLocked(
  assetId: number,
  locked: boolean
): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_asset_locked", { assetId, locked });
}

export async function fetchPreferenceModelStats(): Promise<PreferenceModelStatsDto | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<PreferenceModelStatsDto>("get_preference_model_stats");
}

export async function invokeResetPreferenceModel(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("reset_preference_model");
}

export async function invokeRevealInFinder(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("reveal_in_finder", { path });
}

export async function fetchCleanupLogs(limit = 20): Promise<CleanupLogDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<CleanupLogDto[]>("get_cleanup_logs", { limit });
}

export async function fetchPhotoKitAlbums(): Promise<PhotoKitAlbumDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<PhotoKitAlbumDto[]>("get_photokit_albums");
}

export async function fetchPhotoKitAlbumAssets(
  albumLocalId: string,
  limit = 500
): Promise<MediaAssetDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<MediaAssetDto[]>("get_photokit_album_assets", {
    albumLocalId,
    limit
  });
}

export async function fetchAppSettings(): Promise<AppSettings | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<AppSettings>("get_app_settings");
}

export async function persistAppSettings(
  settings: AppSettings
): Promise<AppSettings> {
  if (!isTauriRuntime()) return settings;
  return tauriInvoke<AppSettings>("save_app_settings", { settings });
}

export async function fetchSystemCapabilities(): Promise<SystemCapabilities> {
  if (!isTauriRuntime()) {
    return {
      bridge: {
        bridgeVersion: "web-preview",
        osVersion: "macOS (浏览器预览)",
        supportsAestheticsV15: true,
        supportsFoundationModels: false,
        photoKitAuthStatus: -1
      },
      thumbCacheDir: "（桌面端运行时自动初始化）",
      arch: "arm64",
      os: "macos"
    };
  }
  return tauriInvoke<SystemCapabilities>("get_system_capabilities");
}

export function previewAlbumDeletion(albumLocalId: string) {
  return tauriInvoke<string[]>("preview_album_deletion", { albumLocalId });
}

export function deletePhotoKitAlbum(album: PhotoKitAlbumDto, assetIds: string[] | null) {
  return tauriInvoke<string | null>("delete_photokit_album", {
    albumLocalId: album.localId,
    title: album.title,
    assetIds
  });
}

export async function fetchSemanticGraphOverview(options?: {
  samplePerConcept?: number;
  maxPhotos?: number;
  onlyUnreviewed?: boolean;
  demoAssets?: MediaAssetDto[];
}): Promise<SemanticGraphDto> {
  if (!isTauriRuntime()) {
    return buildDemoOverviewGraph(
      options?.demoAssets ?? [],
      options?.samplePerConcept ?? 2,
      options?.maxPhotos ?? 48,
      options?.onlyUnreviewed ?? false
    );
  }
  return tauriInvoke<SemanticGraphDto>("semantic_graph_overview", {
    samplePerConcept: options?.samplePerConcept,
    maxPhotos: options?.maxPhotos,
    onlyUnreviewed: options?.onlyUnreviewed
  });
}

export async function fetchSemanticGraphTopic(
  tag: string,
  options?: {
    limit?: number;
    minSimilarity?: number;
    onlyUnreviewed?: boolean;
    demoAssets?: MediaAssetDto[];
  }
): Promise<SemanticGraphDto> {
  if (!isTauriRuntime()) {
    return buildDemoTopicGraph(
      options?.demoAssets ?? [],
      tag,
      options?.limit ?? 60,
      options?.minSimilarity ?? 0.76,
      options?.onlyUnreviewed ?? false
    );
  }
  return tauriInvoke<SemanticGraphDto>("semantic_graph_topic", {
    tag,
    limit: options?.limit,
    minSimilarity: options?.minSimilarity,
    onlyUnreviewed: options?.onlyUnreviewed
  });
}

export async function fetchSemanticGraphPhoto(
  assetId: number,
  options?: {
    depth?: number;
    limit?: number;
    minSimilarity?: number;
    includeConcepts?: boolean;
    demoAssets?: MediaAssetDto[];
  }
): Promise<SemanticGraphDto> {
  if (!isTauriRuntime()) {
    return buildDemoPhotoGraph(
      options?.demoAssets ?? [],
      assetId,
      options?.depth ?? 2,
      options?.limit ?? 56,
      options?.minSimilarity ?? 0.72,
      options?.includeConcepts ?? true
    );
  }
  return tauriInvoke<SemanticGraphDto>("semantic_graph_photo", {
    assetId,
    depth: options?.depth,
    limit: options?.limit,
    minSimilarity: options?.minSimilarity,
    includeConcepts: options?.includeConcepts
  });
}

export async function fetchSemanticRandomSeed(options?: {
  onlyUnreviewed?: boolean;
  demoAssets?: MediaAssetDto[];
}): Promise<number | null> {
  if (!isTauriRuntime()) {
    const candidates = (options?.demoAssets ?? []).filter(
      (a) => a.mediaType === "image" && (!options?.onlyUnreviewed || !a.reviewed)
    );
    if (!candidates.length) return null;
    return candidates[Math.floor(Math.random() * candidates.length)].id;
  }
  return tauriInvoke<number | null>("semantic_graph_random_seed", {
    onlyUnreviewed: options?.onlyUnreviewed
  });
}

export async function invokeHybridSearch(
  request: SearchRequest
): Promise<SearchResponseDto> {
  if (!isTauriRuntime()) {
    return {
      query: request.query,
      mode: request.mode ?? "hybrid",
      hits: [],
      total: 0,
      elapsedMs: 1,
      parsedFilters: [],
      semanticAvailable: false,
      semanticUsed: false,
      ocrIndexedCount: 0,
      ocrTotalImages: 0
    };
  }
  return tauriInvoke<SearchResponseDto>("hybrid_search_assets", { request });
}

export async function fetchOcrIndexStatus(): Promise<OcrIndexStatusDto> {
  if (!isTauriRuntime()) {
    return { totalImages: 0, indexedCount: 0, withTextCount: 0, pendingLocalCount: 0 };
  }
  return tauriInvoke<OcrIndexStatusDto>("get_ocr_index_status");
}

export async function invokeStartOcrBackfill(
  screenshotsOnly = false
): Promise<OcrIndexStatusDto> {
  if (!isTauriRuntime()) {
    return { totalImages: 0, indexedCount: 0, withTextCount: 0, pendingLocalCount: 0 };
  }
  return tauriInvoke<OcrIndexStatusDto>("start_ocr_backfill", { screenshotsOnly });
}

export async function fetchAssetOcrText(
  assetId: number,
  forceRefresh = false
): Promise<AssetOcrTextDto> {
  if (!isTauriRuntime()) {
    return { assetId, text: null, status: 2, freshlyRecognized: false };
  }
  return tauriInvoke<AssetOcrTextDto>("get_asset_ocr_text", { assetId, forceRefresh });
}

export async function fetchSemanticTextStatus(): Promise<TextModelStatusDto> {
  if (!isTauriRuntime()) {
    return {
      installed: false,
      imageIndexReady: false,
      imageIndexedCount: 0,
      vocabSize: 0,
      releaseUrl: ""
    };
  }
  return tauriInvoke<TextModelStatusDto>("semantic_text_status");
}

export async function invokeManageSemanticText(
  action: "download" | "import" | "remove",
  directory?: string
): Promise<TextModelStatusDto> {
  if (!isTauriRuntime()) {
    return {
      installed: false,
      imageIndexReady: false,
      imageIndexedCount: 0,
      vocabSize: 0,
      releaseUrl: ""
    };
  }
  return tauriInvoke<TextModelStatusDto>("manage_semantic_text", {
    action,
    directory: directory ?? null
  });
}

export async function fetchOcrModelStatus(): Promise<OcrModelStatusDto> {
  if (!isTauriRuntime()) {
    return { required: false, installed: true, releaseUrl: "" };
  }
  return tauriInvoke("ocr_model_status");
}

export async function invokeManageOcrModel(
  action: "download" | "import" | "remove",
  directory?: string
): Promise<OcrModelStatusDto> {
  if (!isTauriRuntime()) {
    return { required: false, installed: true, releaseUrl: "" };
  }
  return tauriInvoke("manage_ocr_model", {
    action,
    directory: directory ?? null
  });
}
