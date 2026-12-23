import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { isTauriRuntime, pickLocalDirectory, tauriInvoke } from "@/api/tauri";
import {
  DEFAULT_APP_ICON,
  DEFAULT_APP_ICON_BACKDROP,
  normalizeAppIcon,
  normalizeAppIconBackdrop,
  syncDocumentFavicon
} from "@/components/common/appIcons";
import {
  DEFAULT_SEARCH_SHORTCUT,
  normalizeSearchShortcut
} from "@/utils/shortcut";
import type { SemanticStatus } from "@/types/media";
import {
  fetchAppSettings,
  fetchSystemCapabilities,
  invokeRequestPhotoKitPermission,
  persistAppSettings
} from "@/api/commands";
import { useLibraryStore } from "@/stores/library";
import type {
  AppSettings,
  SystemCapabilities
} from "@/types/media";

const WEB_ICON_STORAGE_KEY = "kurobox_app_icon";
const WEB_BACKDROP_STORAGE_KEY = "kurobox_app_icon_backdrop";
const WEB_SEARCH_SHORTCUT_STORAGE_KEY = "kurobox_search_shortcut";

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
  appIconBackdrop: DEFAULT_APP_ICON_BACKDROP,
  searchShortcut: DEFAULT_SEARCH_SHORTCUT
};

export type SettingsTab = "general" | "organize" | "search" | "models" | "storage";

const SECTION_TAB_MAP: Record<string, SettingsTab> = {
  "classification-settings": "models",
  "paint-settings": "models",
  "search-settings": "search"
};

const VALID_SETTINGS_TABS = new Set<SettingsTab>([
  "general",
  "organize",
  "search",
  "models",
  "storage"
]);

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<AppSettings>({ ...DEFAULT_SETTINGS });
  const capabilities = ref<SystemCapabilities | null>(null);
  const isWindows = computed(() => {
    if (capabilities.value?.os) return capabilities.value.os === "windows";
    return typeof navigator !== "undefined" && /Win/i.test(navigator.platform || navigator.userAgent);
  });
  const supportsSystemPhotos = computed(() => {
    if (capabilities.value?.supportsSystemPhotos !== undefined) {
      return capabilities.value.supportsSystemPhotos;
    }
    return !isWindows.value;
  });
  const supportsLivePhotoSlim = computed(() => {
    if (capabilities.value?.supportsLivePhotoSlim !== undefined) {
      return capabilities.value.supportsLivePhotoSlim;
    }
    return !isWindows.value;
  });
  const supportsCloudThumbnails = computed(() => {
    if (capabilities.value?.supportsCloudThumbnails !== undefined) {
      return capabilities.value.supportsCloudThumbnails;
    }
    return !isWindows.value;
  });
  const fileManagerName = computed(() => (isWindows.value ? "资源管理器" : "访达"));
  const trashName = computed(() => (isWindows.value ? "回收站" : "废纸篓"));
  const settingsModalOpen = ref(false);
  const settingsActiveTab = ref<SettingsTab>("general");
  const settingsFocusTarget = ref<string | null>(null);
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
      const [caps] = await Promise.all([
        fetchSystemCapabilities(),
        refreshSemantic()
      ]);
      capabilities.value = caps;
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
          appIconBackdrop: normalizeAppIconBackdrop(saved.appIconBackdrop),
          searchShortcut: normalizeSearchShortcut(saved.searchShortcut)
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
        const storedShortcut = localStorage.getItem(WEB_SEARCH_SHORTCUT_STORAGE_KEY);
        if (storedShortcut !== null) {
          settings.value.searchShortcut = normalizeSearchShortcut(storedShortcut);
        }
      }
      syncDocumentFavicon(settings.value.appIcon, settings.value.appIconBackdrop);
      await refreshCapabilities();
    } catch {
      syncDocumentFavicon(settings.value.appIcon, settings.value.appIconBackdrop);
    }
  }

  async function updateSettings(patch: Partial<AppSettings>) {
    const previous = settings.value;
    const prevThreshold = previous.largeVideoThresholdMb;
    const nextPatch: Partial<AppSettings> = { ...patch };
    if (nextPatch.appIcon !== undefined) {
      nextPatch.appIcon = normalizeAppIcon(nextPatch.appIcon);
    }
    if (nextPatch.appIconBackdrop !== undefined) {
      nextPatch.appIconBackdrop = normalizeAppIconBackdrop(nextPatch.appIconBackdrop);
    }
    if (nextPatch.searchShortcut !== undefined) {
      nextPatch.searchShortcut = normalizeSearchShortcut(nextPatch.searchShortcut);
    }
    settings.value = { ...settings.value, ...nextPatch };
    const changed = settings.value;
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
    if (nextPatch.searchShortcut !== undefined && !isTauriRuntime()) {
      try {
        localStorage.setItem(WEB_SEARCH_SHORTCUT_STORAGE_KEY, settings.value.searchShortcut);
      } catch {
        // 忽略存储受限异常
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
    } catch (e) {
      if (isTauriRuntime() && (patch.studioCacheMb !== undefined || patch.studioDays !== undefined)) {
        if (settings.value === changed) settings.value = previous;
        useLibraryStore().showToast("缓存设置未保存，请重试。" + String(e));
      }
    }
  }

  async function requestPhotoKitPermission(): Promise<number> {
    const status = await invokeRequestPhotoKitPermission();
    await refreshCapabilities();
    return status;
  }

  function openSettings(tab?: SettingsTab | unknown, focusId?: string) {
    if (typeof tab === "string" && VALID_SETTINGS_TABS.has(tab as SettingsTab)) {
      settingsActiveTab.value = tab as SettingsTab;
    } else if (focusId && SECTION_TAB_MAP[focusId]) {
      settingsActiveTab.value = SECTION_TAB_MAP[focusId];
    }
    if (focusId) {
      settingsFocusTarget.value = focusId;
    }
    settingsModalOpen.value = true;
    void refreshCapabilities();
  }

  function navigateSettingsSection(targetId: string) {
    const mapped = SECTION_TAB_MAP[targetId];
    if (mapped) {
      settingsActiveTab.value = mapped;
    }
    settingsFocusTarget.value = targetId;
  }

  function clearSettingsFocusTarget() {
    settingsFocusTarget.value = null;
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
    isWindows,
    supportsSystemPhotos,
    supportsLivePhotoSlim,
    supportsCloudThumbnails,
    fileManagerName,
    trashName,
    settingsModalOpen,
    settingsActiveTab,
    settingsFocusTarget,
    scanSourceModalOpen,
    initSettings,
    refreshCapabilities,
    updateSettings,
    requestPhotoKitPermission,
    openSettings,
    navigateSettingsSection,
    clearSettingsFocusTarget,
    closeSettings,
    openScanSourceModal,
    closeScanSourceModal
  };
});
