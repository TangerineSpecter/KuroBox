import { defineStore } from "pinia";
import { ref } from "vue";
import { isTauriRuntime, pickLocalDirectory, tauriInvoke } from "@/api/tauri";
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

const DEFAULT_SETTINGS: AppSettings = {
  scanUnreviewedOnly: true,
  largeVideoThresholdMb: 300,
  safeDeleteToTrash: true,
  similarityLevel: "standard",
  enableVisionAi: false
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
      const directory = action === "import" ? await pickLocalDirectory("选择包含 SigLIPImage.mlpackage 的文件夹") : null;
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
        settings.value = { ...DEFAULT_SETTINGS, ...saved };
      }
      await refreshCapabilities();
    } catch {
      // 保持默认配置
    }
  }

  async function updateSettings(patch: Partial<AppSettings>) {
    const prevThreshold = settings.value.largeVideoThresholdMb;
    settings.value = { ...settings.value, ...patch };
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
