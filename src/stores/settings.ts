import { defineStore } from "pinia";
import { ref } from "vue";
import {
  fetchAppSettings,
  fetchSystemCapabilities,
  persistAppSettings
} from "@/api/commands";
import type { AppSettings, SystemCapabilities } from "@/types/media";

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
  const settingsModalOpen = ref(false);
  const scanSourceModalOpen = ref(false);

  async function initSettings() {
    try {
      const saved = await fetchAppSettings();
      if (saved) {
        settings.value = { ...DEFAULT_SETTINGS, ...saved };
      }
      capabilities.value = await fetchSystemCapabilities();
    } catch {
      // 保持默认配置
    }
  }

  async function updateSettings(patch: Partial<AppSettings>) {
    settings.value = { ...settings.value, ...patch };
    try {
      await persistAppSettings(settings.value);
    } catch {
      // 非 Tauri 环境下忽略持久化错误
    }
  }

  function openSettings() {
    settingsModalOpen.value = true;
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
    capabilities,
    settingsModalOpen,
    scanSourceModalOpen,
    initSettings,
    updateSettings,
    openSettings,
    closeSettings,
    openScanSourceModal,
    closeScanSourceModal
  };
});
