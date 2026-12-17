import { isTauriRuntime, tauriInvoke } from "@/api/tauri";
import type {
  AppSettings,
  AssetGroupDto,
  CategoryKey,
  CleanupResult,
  LibraryOverview,
  MediaAssetDto,
  ScanProgress,
  ScanSourceDto,
  SystemCapabilities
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
  largeVideoThresholdMb = 300
): Promise<MediaAssetDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<MediaAssetDto[]>("get_category_assets", {
    category,
    limit,
    offset,
    largeVideoThresholdMb
  });
}

export async function fetchAssetGroups(
  groupType?: string | null,
  limit = 60
): Promise<AssetGroupDto[]> {
  if (!isTauriRuntime()) return [];
  return tauriInvoke<AssetGroupDto[]>("get_asset_groups", {
    groupType: groupType ?? null,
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

export async function invokeCleanupAssets(
  assetIds: number[],
  category: string
): Promise<CleanupResult> {
  return tauriInvoke<CleanupResult>("cleanup_assets", {
    assetIds,
    category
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
