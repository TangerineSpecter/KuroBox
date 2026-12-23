import { defineStore } from "pinia";
import { ref } from "vue";
import { isTauriRuntime, pickLocalDirectory, tauriInvoke } from "@/api/tauri";
import {
  DEFAULT_APP_ICON,
  DEFAULT_APP_ICON_BACKDROP,
  normalizeAppIcon,
  normalizeAppIconBackdrop,
  syncDocumentFavicon
} from "@/components/common/appIcons";
import type { SemanticStatus } from "@/types/media";
import {
  fetchAppSettings,
  fetchSystemCapabilities,
  fetchThumbCacheStats,
  invokeClearThumbCache,
  invokeRequestPhotoKitPermission,
  persistAppSettings
} from "@/api/commands";
import { useLibraryStore } from "@/stores/library";
import type {
  AppSettings,
  SystemCapabilities,
  ThumbCacheStatsDto
} from "@/types/media";

const WEB_ICON_STORAGE_KEY = "kurobox_app_icon";
const WEB_BACKDROP_STORAGE_KEY = "kurobox_app_icon_backdrop";

const DEFAULT_SETTINGS: AppSettings = {
  scanUnreviewedOnly: true,
  largeVideoThresholdMb: 300,
  safeDeleteToTrash: true,
  similarityLevel: "standard",
  enableVisionAi: false,
  originalPolicy: "manual",
  studioCacheMb: 1024,
  studioDays: 7,
  appIcon: DEFAULT_APP_ICON,
  appIconBackdrop: DEFAULT_APP_ICON_BACKDROP
};

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<AppSettings>({ ...DEFAULT_SETTINGS });
  const capabilities = ref<SystemCapabilities | null>(null);
  const thumbCacheStats = ref<ThumbCacheStatsDto>({
    fileCount: 0,
    totalBytes: 0
  });
  const settingsModalOpen = ref(false);
  const scanSourceModalOpen = ref(false);

  const semantic = ref<SemanticStatus>({ enabled: false, installed: false, count: 0, total: 0 });
  const semanticBusy = ref(false);
  const semanticError = ref("");

  async function refreshSemantic() {
    if (isTauriRuntime()) semantic.value = await tauriInvoke<SemanticStatus>("semantic_status");
  }

  async function manageSemantic(action: "enable" | "disable" | "remove" | "import") {
    if (semanticBusy.value) return;
    semanticBusy.value = true;
    semanticError.value = "";
    try {
      const directory = action === "import" ? await pickLocalDirectory("请选择解压得到的分类包文件夹") : null;
      if (action === "import" && !directory) return;
      await tauriInvoke("manage_semantic", { action, directory });
    } catch (error) {
      semanticError.value = String(error);
    } finally {
      semanticBusy.value = false;
      await refreshSemantic();
    }
  }

  async function refreshCapabilities() {
    try {
      const [caps, cacheStats] = await Promise.all([
        fetchSystemCapabilities(),
        fetchThumbCacheStats(),
        refreshSemantic()
      ]);
      capabilities.value = caps;
      thumbCacheStats.value = cacheStats;
    } catch {
      // 忽略预览环境异常
    }
  }

  async function initSettings() {
    try {
      const saved = await fetchAppSettings();
      if (saved) {
        settings.value = {
          ...DEFAULT_SETTINGS,
          ...saved,
          appIcon: normalizeAppIcon(saved.appIcon),
          appIconBackdrop: normalizeAppIconBackdrop(saved.appIconBackdrop)
        };
      } else if (!isTauriRuntime()) {
        const storedIcon = localStorage.getItem(WEB_ICON_STORAGE_KEY);
        if (storedIcon) {
          settings.value.appIcon = normalizeAppIcon(storedIcon);
        }
        const storedBackdrop = localStorage.getItem(WEB_BACKDROP_STORAGE_KEY);
        if (storedBackdrop) {
          settings.value.appIconBackdrop = normalizeAppIconBackdrop(storedBackdrop);
        }
      }
      syncDocumentFavicon(settings.value.appIcon, settings.value.appIconBackdrop);
      await refreshCapabilities();
    } catch {
      syncDocumentFavicon(settings.value.appIcon, settings.value.appIconBackdrop);
    }
  }

  async function updateSettings(patch: Partial<AppSettings>) {
    const prevThreshold = settings.value.largeVideoThresholdMb;
    const nextPatch: Partial<AppSettings> = { ...patch };
    if (nextPatch.appIcon !== undefined) {
      nextPatch.appIcon = normalizeAppIcon(nextPatch.appIcon);
    }
    if (nextPatch.appIconBackdrop !== undefined) {
      nextPatch.appIconBackdrop = normalizeAppIconBackdrop(nextPatch.appIconBackdrop);
    }
    settings.value = { ...settings.value, ...nextPatch };
    if (nextPatch.appIcon !== undefined || nextPatch.appIconBackdrop !== undefined) {
      syncDocumentFavicon(settings.value.appIcon, settings.value.appIconBackdrop);
      if (!isTauriRuntime()) {
        try {
          localStorage.setItem(WEB_ICON_STORAGE_KEY, settings.value.appIcon);
          localStorage.setItem(WEB_BACKDROP_STORAGE_KEY, settings.value.appIconBackdrop);
        } catch {
          // 忽略存储受限异常
        }
      }
    }
    try {
      await persistAppSettings(settings.value);
      if (
        patch.largeVideoThresholdMb !== undefined &&
        patch.largeVideoThresholdMb !== prevThreshold
      ) {
        const library = useLibraryStore();
        await library.refreshFromBackend(true);
      }
    } catch {
      // 非 Tauri 环境下忽略持久化错误
    }
  }

  async function requestPhotoKitPermission(): Promise<number> {
    const status = await invokeRequestPhotoKitPermission();
    await refreshCapabilities();
    return status;
  }

  async function clearThumbCache() {
    thumbCacheStats.value = await invokeClearThumbCache();
  }

  function openSettings() {
    settingsModalOpen.value = true;
    void refreshCapabilities();
  }

  function closeSettings() {
    settingsModalOpen.value = false;
  }

  function openScanSourceModal() {
    scanSourceModalOpen.value = true;
  }

  function closeScanSourceModal() {
    scanSourceModalOpen.value = false;
  }

  return {
    settings,
    semantic, semanticBusy, semanticError, manageSemantic,
    capabilities,
    thumbCacheStats,
    settingsModalOpen,
    scanSourceModalOpen,
    initSettings,
    refreshCapabilities,
    updateSettings,
    requestPhotoKitPermission,
    clearThumbCache,
    openSettings,
    closeSettings,
    openScanSourceModal,
    closeScanSourceModal
  };
});
