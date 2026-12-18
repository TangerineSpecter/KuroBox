import { isTauriRuntime, tauriInvoke } from "@/api/tauri";
import type {
  AppSettings,
  AssetGroupDto,
  AssetPageDto,
  AssetQueryFilter,
  CategoryKey,
  CleanupLogDto,
  CleanupResult,
  LibraryOverview,
  MediaAssetDto,
  PhotoKitAlbumDto,
  ScanProgress,
  ScanSourceDto,
  SystemCapabilities,
  ThumbCacheStatsDto
} from "@/types/media";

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

export async function fetchThumbCacheStats(): Promise<ThumbCacheStatsDto> {
  if (!isTauriRuntime()) return { fileCount: 0, totalBytes: 0 };
  return tauriInvoke<ThumbCacheStatsDto>("get_thumb_cache_stats");
}

export async function invokeClearThumbCache(): Promise<ThumbCacheStatsDto> {
  if (!isTauriRuntime()) return { fileCount: 0, totalBytes: 0 };
  return tauriInvoke<ThumbCacheStatsDto>("clear_thumb_cache");
}

export async function invokeResetLibraryIndex(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("reset_library_index");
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
