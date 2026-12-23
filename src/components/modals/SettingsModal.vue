<script setup lang="ts">
import StorageSettings from "@/components/gallery/StorageSettings.vue";
import StudioSettings from "@/components/gallery/StudioSettings.vue";
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  fetchOcrModelStatus,
  fetchPreferenceModelStats,
  invokeManageOcrModel,
  invokeResetPreferenceModel
} from "@/api/commands";
import { isTauriRuntime, openExternalUrl } from "@/api/tauri";
import AppLogoIcon from "@/components/common/AppLogoIcon.vue";
import {
  APP_ICON_BACKDROP_OPTIONS,
  APP_ICON_OPTIONS,
  type AppIconBackdropOption,
  type AppIconOption
} from "@/components/common/appIcons";
import { open } from "@tauri-apps/plugin-dialog";
import { useUpdaterStore } from "@/stores/updater";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSearchStore } from "@/stores/search";
import { useSettingsStore, type SettingsTab } from "@/stores/settings";
import type { PreferenceModelStatsDto, SimilarityLevel } from "@/types/media";
import { formatBytes, formatDateTime, photoKitStatusText } from "@/utils/format";
import {
  DEFAULT_SEARCH_SHORTCUT,
  SEARCH_SHORTCUT_PRESETS,
  captureShortcutFromEvent,
  formatShortcutForDisplay
} from "@/utils/shortcut";

const storageRevision = ref(0);
const settingsStore = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();
const searchStore = useSearchStore();

const updates = useUpdaterStore();
const inTauri = isTauriRuntime();
const reclusterBusy = ref(false);
const confirmRemove = ref(false);
const prefStats = ref<PreferenceModelStatsDto | null>(null);
const prefBusy = ref(false);
const confirmResetPref = ref(false);
const confirmRemoveTextModel = ref(false);
const confirmRemoveOcrModel = ref(false);
const ocrModelStatus = ref({ required: false, installed: false, releaseUrl: "" });
const ocrModelBusy = ref(false);
const ocrModelError = ref("");

async function refreshOcrModelStatus() {
  try {
    ocrModelStatus.value = await fetchOcrModelStatus();
  } catch {
    // 忽略预览环境异常
  }
}

async function handleManageOcrModel(action: "download" | "import" | "remove") {
  if (ocrModelBusy.value) return;
  ocrModelBusy.value = true;
  ocrModelError.value = "";
  try {
    let directory: string | undefined;
    if (action === "import") {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "选择解压后的 PP-OCRv4 模型文件夹"
      });
      if (!picked || Array.isArray(picked)) return;
      directory = picked;
    }
    ocrModelStatus.value = await invokeManageOcrModel(action, directory);
  } catch (err) {
    ocrModelError.value = String(err);
  } finally {
    ocrModelBusy.value = false;
  }
}

watch(
  () => settingsStore.settingsModalOpen,
  (isOpen) => {
    if (isOpen && settingsStore.isWindows) void refreshOcrModelStatus();
  },
  { immediate: true }
);
const recordingShortcut = ref(false);
const shortcutError = ref("");
const contentScrollRef = ref<HTMLElement | null>(null);
const highlightedSectionId = ref<string | null>(null);
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

interface NavItem {
  key: SettingsTab;
  label: string;
  desc: string;
}

const navItems = computed<NavItem[]>(() => {
  const items: NavItem[] = [
    { key: "general", label: "通用设置", desc: "应用图标、全局搜索快捷键与软件更新" },
    { key: "organize", label: "整理与浏览", desc: "筛选门槛、相似分组、原图加载与推荐偏好" }
  ];
  if (inTauri) {
    items.push(
      { key: "search", label: "智能搜图", desc: "管理本地图内文字索引与中英文画面搜图包" },
      { key: "models", label: "AI 扩展包", desc: "基础分析开关、增强内容分类与漫画自动上色" }
    );
  }
  items.push({ key: "storage", label: "存储与权限", desc: "本地占用与缓存清理、相册权限及删除记录" });
  return items;
});

const activeTab = computed<SettingsTab>(() => {
  const valid = navItems.value.some((item) => item.key === settingsStore.settingsActiveTab);
  return valid ? settingsStore.settingsActiveTab : "general";
});

const activeNavMeta = computed(
  () => navItems.value.find((item) => item.key === activeTab.value) ?? navItems.value[0]!
);

function selectTab(key: SettingsTab) {
  settingsStore.settingsActiveTab = key;
}

function isTabBusy(key: SettingsTab): boolean {
  if (key === "search") return searchStore.ocrBackfillBusy || searchStore.textModelBusy || ocrModelBusy.value;
  if (key === "models") return settingsStore.semanticBusy;
  return false;
}

const prefStageLabel = computed(() => prefStats.value?.stage || "冷启动规则");

async function loadPrefStats() {
  if (!inTauri) return;
  try {
    prefStats.value = await fetchPreferenceModelStats();
  } catch {
    prefStats.value = null;
  }
}

async function handleResetPrefModel() {
  if (!inTauri || prefBusy.value) return;
  prefBusy.value = true;
  try {
    await invokeResetPreferenceModel();
    confirmResetPref.value = false;
    await loadPrefStats();
    if (cleanup.swipeFilterCategory === "smart_recommend") {
      void cleanup.refreshSwipeDeck("smart_recommend");
    }
    library.showToast("已重置智能清理偏好记录");
  } catch (err) {
    library.showToast(`重置失败：${String(err)}`);
  } finally {
    prefBusy.value = false;
  }
}

const ocrPercent = computed(() => {
  const { indexedCount, totalImages } = searchStore.ocrStatus;
  if (!totalImages || totalImages <= 0) return 0;
  return Math.min(100, Math.round((indexedCount / totalImages) * 100));
});

const textDownloadPercent = computed(() => {
  const { processed, total } = library.scanProgress;
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((processed / total) * 100));
});

const ocrBackfillPercent = computed(() => {
  const { processed, total } = library.scanProgress;
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((processed / total) * 100));
});

const searchShortcutDisplay = computed(() =>
  formatShortcutForDisplay(settingsStore.settings.searchShortcut)
);

function stopRecordingShortcut() {
  if (!recordingShortcut.value) return;
  recordingShortcut.value = false;
  shortcutError.value = "";
  window.removeEventListener("keydown", onRecordShortcutKey, true);
}

function onRecordShortcutKey(e: KeyboardEvent) {
  if (!recordingShortcut.value) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.isComposing) return;

  if (e.key === "Escape") {
    stopRecordingShortcut();
    return;
  }

  if (
    (e.key === "Backspace" || e.key === "Delete") &&
    !e.metaKey &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.shiftKey
  ) {
    stopRecordingShortcut();
    void settingsStore.updateSettings({ searchShortcut: "" });
    library.showToast("已禁用搜索快捷键");
    return;
  }

  const captured = captureShortcutFromEvent(e);
  if (captured.ignored) return;
  if (captured.error) {
    shortcutError.value = captured.error;
    return;
  }
  if (captured.shortcut) {
    const next = captured.shortcut;
    stopRecordingShortcut();
    void settingsStore.updateSettings({ searchShortcut: next });
    library.showToast(`已将搜索快捷键设为 ${formatShortcutForDisplay(next)}`);
  }
}

function toggleRecordShortcut() {
  if (recordingShortcut.value) {
    stopRecordingShortcut();
    return;
  }
  shortcutError.value = "";
  recordingShortcut.value = true;
  window.addEventListener("keydown", onRecordShortcutKey, true);
}

function applyPresetShortcut(shortcut: string) {
  stopRecordingShortcut();
  void settingsStore.updateSettings({ searchShortcut: shortcut });
}

function disableSearchShortcut() {
  stopRecordingShortcut();
  void settingsStore.updateSettings({ searchShortcut: "" });
  library.showToast("已禁用搜索快捷键");
}

function resetSearchShortcut() {
  stopRecordingShortcut();
  void settingsStore.updateSettings({ searchShortcut: DEFAULT_SEARCH_SHORTCUT });
}

async function handleImportTextModel() {
  if (!inTauri || searchStore.textModelBusy || library.scanProgress.isRunning) return;
  const picked = await open({
    directory: true,
    multiple: false,
    title: "选择解压后的自然语言搜图包文件夹"
  });
  if (typeof picked === "string" && picked) {
    await searchStore.manageTextModel("import", picked);
  }
}

function triggerHighlight(id: string) {
  if (highlightTimer) clearTimeout(highlightTimer);
  highlightedSectionId.value = id;
  highlightTimer = setTimeout(() => {
    highlightedSectionId.value = null;
    highlightTimer = null;
  }, 1300);
}

watch(
  () => settingsStore.settingsModalOpen,
  (isOpen) => {
    confirmResetPref.value = false;
    confirmRemoveTextModel.value = false;
    confirmRemove.value = false;
    if (isOpen) {
      if (!navItems.value.some((item) => item.key === settingsStore.settingsActiveTab)) {
        settingsStore.settingsActiveTab = "general";
      }
      void loadPrefStats();
      void searchStore.refreshStatuses();
    } else {
      stopRecordingShortcut();
    }
  },
  { immediate: true }
);

watch(
  () => settingsStore.settingsActiveTab,
  () => {
    stopRecordingShortcut();
    confirmRemove.value = false;
    confirmRemoveTextModel.value = false;
    confirmResetPref.value = false;
    if (!settingsStore.settingsFocusTarget && contentScrollRef.value) {
      contentScrollRef.value.scrollTop = 0;
    }
  }
);

watch(
  [
    () => settingsStore.settingsModalOpen,
    () => settingsStore.settingsActiveTab,
    () => settingsStore.settingsFocusTarget
  ],
  async ([isOpen, , targetId]) => {
    if (!isOpen || !targetId) return;
    await nextTick();
    const el = document.getElementById(targetId);
    if (el) {
      el.scrollIntoView({ block: "center", behavior: "smooth" });
      el.focus({ preventScroll: true });
      triggerHighlight(targetId);
    }
    settingsStore.clearSettingsFocusTarget();
  },
  { flush: "post" }
);

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onRecordShortcutKey, true);
  if (highlightTimer) clearTimeout(highlightTimer);
});

const SIGLIP_DOWNLOAD_URL = computed(() =>
  settingsStore.isWindows
    ? "https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-onnx-v1/SigLIP2-onnx-offline.zip"
    : "https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip"
);
const GITHUB_REPO_URL = "https://github.com/TangerineSpecter/KuroBox";

const thresholds = [100, 300, 500, 1024];
const similarityOptions: Array<{ key: SimilarityLevel; label: string }> = [
  { key: "strict", label: "严格" },
  { key: "standard", label: "标准" },
  { key: "loose", label: "宽松" }
];

const currentIconOption = computed(
  () => APP_ICON_OPTIONS.find((opt) => opt.key === settingsStore.settings.appIcon) ?? APP_ICON_OPTIONS[0]
);

const currentBackdropOption = computed(
  () =>
    APP_ICON_BACKDROP_OPTIONS.find((opt) => opt.key === settingsStore.settings.appIconBackdrop) ??
    APP_ICON_BACKDROP_OPTIONS[0]
);

const currentIconSummary = computed(() =>
  currentIconOption.value.key === "viewfinder-paper"
    ? currentIconOption.value.shortName
    : `${currentIconOption.value.shortName} · ${currentBackdropOption.value.name}`
);

const semanticPercent = computed(() => {
  const { count, total } = settingsStore.semantic;
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((count / total) * 100));
});

const semanticScanPercent = computed(() => {
  const { processed, total } = library.scanProgress;
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.round((processed / total) * 100));
});

function swatchBackground(opt: AppIconBackdropOption): string {
  const stops = opt.stops.map((s) => `${s.color} ${s.offset}`).join(", ");
  return `linear-gradient(135deg, ${stops})`;
}

async function handleToggleSemantic() {
  if (settingsStore.semanticBusy || library.scanProgress.isRunning) return;
  if (settingsStore.semantic.enabled) {
    await settingsStore.manageSemantic("disable");
  } else {
    await settingsStore.manageSemantic("enable");
  }
}

async function handleSelectAppIcon(opt: AppIconOption) {
  if (settingsStore.settings.appIcon === opt.key) return;
  await settingsStore.updateSettings({ appIcon: opt.key });
  library.showToast(`已切换为「${opt.name}」图标`);
}

async function handleSelectBackdrop(opt: AppIconBackdropOption) {
  const isViewfinder = settingsStore.settings.appIcon === "viewfinder-paper";
  if (settingsStore.settings.appIconBackdrop === opt.key && !isViewfinder) return;
  await settingsStore.updateSettings({
    appIconBackdrop: opt.key,
    ...(isViewfinder ? { appIcon: "polaroid-mist" } : {})
  });
  library.showToast(`已切换外框底色为「${opt.name}」`);
}

function cycleThreshold() {
  const cur = settingsStore.settings.largeVideoThresholdMb;
  const idx = thresholds.indexOf(cur);
  const next = thresholds[(idx + 1) % thresholds.length];
  settingsStore.updateSettings({ largeVideoThresholdMb: next });
}

async function handleSelectSimilarity(key: SimilarityLevel) {
  await settingsStore.updateSettings({ similarityLevel: key });
}

async function handleRecluster() {
  reclusterBusy.value = true;
  try {
    await library.reclusterWithCurrentSettings();
  } finally {
    reclusterBusy.value = false;
  }
}

async function handleRequestPhotoKit() {
  const status = await settingsStore.requestPhotoKitPermission();
  library.showToast(`系统“照片”图库权限：${photoKitStatusText(status)}`);
}

async function handleResetIndex() {
  library.resetDemoData();
  await cleanup.refreshSwipeDeck();
  settingsStore.closeSettings();
}

async function openLink(url: string) {
  try {
    await openExternalUrl(url);
  } catch (err) {
    library.showToast(`无法打开浏览器：${String(err)}`);
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="settingsStore.settingsModalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(24,22,18,0.48)] p-4 backdrop-blur-[3px]"
      role="dialog"
      aria-modal="true"
      aria-label="偏好设置"
      @click.self="settingsStore.closeSettings"
    >
      <div
        class="flex h-[min(640px,86vh)] w-full max-w-[820px] overflow-hidden rounded-[22px] border border-[var(--card-border)] bg-[var(--bg-paper)] shadow-[0_24px_54px_rgba(20,18,14,0.3)]"
      >
        <!-- 左侧分组导航栏 -->
        <aside class="flex w-[188px] shrink-0 flex-col justify-between border-r border-[var(--divider-light)] bg-[#F3EDE0] p-3">
          <div class="flex flex-col gap-3">
            <div class="px-2 pt-1">
              <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">偏好设置</div>
              <div v-if="inTauri" class="mt-0.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                黑猫相册 v{{ updates.current }}
              </div>
            </div>

            <nav class="flex flex-col gap-1" role="tablist" aria-label="设置分组">
              <button
                v-for="item in navItems"
                :key="item.key"
                type="button"
                role="tab"
                :aria-selected="activeTab === item.key"
                class="flex cursor-pointer items-center justify-between gap-2 rounded-[11px] px-2.5 py-2 text-left text-[13px] transition"
                :class="
                  activeTab === item.key
                    ? 'bg-[var(--card-dark)] font-bold text-[var(--ink-on-dark)] shadow-[0_2px_6px_rgba(20,18,14,0.16)]'
                    : 'font-semibold text-[var(--ink-secondary)] hover:bg-[#E9E1CE] hover:text-[var(--ink-primary)]'
                "
                @click="selectTab(item.key)"
              >
                <span class="flex min-w-0 items-center gap-2">
                  <!-- 分组图标 -->
                  <svg v-if="item.key === 'general'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 opacity-85" aria-hidden="true">
                    <circle cx="12" cy="12" r="3" />
                    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c0 .66.26 1.3.73 1.77.47.47 1.11.73 1.77.73H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
                  </svg>
                  <svg v-else-if="item.key === 'organize'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 opacity-85" aria-hidden="true">
                    <path d="M4 6h16M4 12h10M4 18h6" />
                    <circle cx="17.5" cy="14.5" r="2.5" />
                    <path d="m19.5 16.5 2 2" />
                  </svg>
                  <svg v-else-if="item.key === 'search'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 opacity-85" aria-hidden="true">
                    <circle cx="11" cy="11" r="7" />
                    <path d="M20 20l-3.5-3.5" />
                  </svg>
                  <svg v-else-if="item.key === 'models'" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 opacity-85" aria-hidden="true">
                    <path d="M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3L12 3z" />
                  </svg>
                  <svg v-else width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 opacity-85" aria-hidden="true">
                    <ellipse cx="12" cy="5" rx="8" ry="3" />
                    <path d="M4 5v14c0 1.66 3.58 3 8 3s8-1.34 8-3V5" />
                    <path d="M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3" />
                  </svg>
                  <span class="truncate">{{ item.label }}</span>
                </span>
                <span
                  v-if="isTabBusy(item.key)"
                  class="h-2 w-2 shrink-0 animate-pulse rounded-full bg-[var(--accent-gold-bar)]"
                  title="后台任务运行中"
                ></span>
              </button>
            </nav>
          </div>

          <div class="flex flex-col gap-1.5 border-t border-[var(--divider-light)] pt-2.5">
            <button
              v-if="!inTauri"
              type="button"
              class="cursor-pointer rounded-[10px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--ink-secondary)] transition hover:bg-[#EAE3D2]"
              @click="handleResetIndex"
            >
              恢复示例数据
            </button>
            <button
              type="button"
              class="inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-[10px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1.5 text-[12px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#EAE3D2]"
              title="访问黑猫相册 GitHub 仓库"
              @click="openLink(GITHUB_REPO_URL)"
            >
              <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                <path
                  d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z"
                />
              </svg>
              <span>GitHub</span>
              <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="opacity-60">
                <path d="M7 17L17 7M9 7h8v8" />
              </svg>
            </button>
          </div>
        </aside>

        <!-- 右侧分组内容区 -->
        <div class="flex min-w-0 flex-1 flex-col bg-[var(--bg-paper)]">
          <header class="flex shrink-0 items-center justify-between gap-3 border-b border-[var(--divider-light)] bg-[var(--card-light)]/80 px-5 py-3.5">
            <div class="min-w-0">
              <h2 class="text-[16px] font-extrabold leading-tight text-[var(--ink-primary)]">
                {{ activeNavMeta.label }}
              </h2>
              <p class="mt-0.5 truncate text-[12px] text-[var(--ink-muted)]">
                {{ activeNavMeta.desc }}
              </p>
            </div>
            <button
              type="button"
              class="circle-btn shrink-0"
              style="width: 30px; height: 30px"
              aria-label="关闭设置"
              @click="settingsStore.closeSettings"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
                <path d="M18 6L6 18M6 6l12 12" />
              </svg>
            </button>
          </header>

          <div
            ref="contentScrollRef"
            class="flex flex-1 flex-col gap-4 overflow-y-auto px-5 py-4"
            role="tabpanel"
            :aria-label="activeNavMeta.label"
          >
            <!-- ==================== 通用设置 ==================== -->
            <template v-if="activeTab === 'general'">
              <div class="settings-group">
                <div class="settings-group-title">应用外观</div>
                <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
                  <div class="flex items-center justify-between gap-2">
                    <div>
                      <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">图标设置</div>
                      <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                        {{ settingsStore.isWindows ? "切换侧边栏、窗口与任务栏应用图标，选择后立即生效" : "切换侧边栏与程序坞（Dock）应用图标，选择后立即生效" }}
                      </div>
                    </div>
                    <span class="shrink-0 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)]">
                      {{ currentIconSummary }}
                    </span>
                  </div>

                  <div class="mt-2.5 grid grid-cols-2 gap-2 sm:grid-cols-4">
                    <button
                      v-for="opt in APP_ICON_OPTIONS"
                      :key="opt.key"
                      type="button"
                      :aria-pressed="settingsStore.settings.appIcon === opt.key"
                      class="group relative flex cursor-pointer flex-col items-center gap-1.5 rounded-[12px] border px-2 py-2.5 text-center transition"
                      :class="
                        settingsStore.settings.appIcon === opt.key
                          ? 'border-[var(--accent-red)] bg-[#FAF2EC] shadow-[0_2px_8px_rgba(169,81,64,0.12)]'
                          : 'border-[var(--card-border)] bg-[#FAF6EC] hover:border-[#CBBFA8] hover:bg-[#F5EFE0]'
                      "
                      @click="handleSelectAppIcon(opt)"
                    >
                      <span
                        v-if="settingsStore.settings.appIcon === opt.key"
                        class="absolute top-1.5 right-1.5 flex h-4 w-4 items-center justify-center rounded-full bg-[var(--accent-red)] text-[#FAF6EE]"
                        aria-hidden="true"
                      >
                        <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round">
                          <path d="M20 6L9 17l-5-5" />
                        </svg>
                      </span>
                      <AppLogoIcon
                        :icon="opt.key"
                        :backdrop="settingsStore.settings.appIconBackdrop"
                        :size="48"
                        class="drop-shadow-[0_3px_8px_rgba(45,38,26,0.14)] transition-transform duration-150 group-hover:scale-105"
                      />
                      <div class="text-[12px] font-bold leading-tight text-[var(--ink-primary)]">
                        {{ opt.shortName }}
                      </div>
                    </button>
                  </div>

                  <div class="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--divider-light)] pt-2.5">
                    <div class="flex items-center gap-2 text-[12px]">
                      <span class="font-bold text-[var(--ink-primary)]">外框底色</span>
                      <span class="text-[11.5px] text-[var(--ink-muted)]">{{ currentBackdropOption.name }}</span>
                    </div>
                    <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="外框底色">
                      <button
                        v-for="color in APP_ICON_BACKDROP_OPTIONS"
                        :key="color.key"
                        type="button"
                        role="radio"
                        :aria-checked="settingsStore.settings.appIconBackdrop === color.key"
                        :aria-label="color.name"
                        :title="color.name"
                        class="relative flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[8px] border transition hover:scale-105"
                        :class="
                          settingsStore.settings.appIconBackdrop === color.key
                            ? 'ring-2 ring-[var(--ink-primary)] ring-offset-2 ring-offset-[var(--card-light)]'
                            : 'opacity-90 hover:opacity-100'
                        "
                        :style="{
                          background: swatchBackground(color),
                          borderColor: color.border || 'rgba(28, 27, 23, 0.14)'
                        }"
                        @click="handleSelectBackdrop(color)"
                      >
                        <svg
                          v-if="settingsStore.settings.appIconBackdrop === color.key"
                          width="12"
                          height="12"
                          viewBox="0 0 24 24"
                          fill="none"
                          :stroke="color.lightCheck ? '#FFFFFF' : '#1E1D19'"
                          stroke-width="3.2"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                          aria-hidden="true"
                        >
                          <path d="M20 6L9 17l-5-5" />
                        </svg>
                      </button>
                    </div>
                  </div>
                </section>
              </div>

              <div class="settings-group">
                <div class="settings-group-title">快捷键</div>
                <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <div class="min-w-0">
                      <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">呼出搜索快捷键</div>
                      <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                        若与其他软件冲突，可录制新组合、选择预设或禁用
                      </div>
                    </div>
                    <div class="flex shrink-0 flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        class="cursor-pointer rounded-[9px] border px-3 py-1 text-[12px] font-bold transition"
                        :class="
                          recordingShortcut
                            ? 'border-[var(--accent-red)] bg-[#FAF0EC] text-[var(--accent-red)] ring-2 ring-[rgba(169,81,64,0.16)]'
                            : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-primary)] hover:bg-[#EFE8D8]'
                        "
                        @click="toggleRecordShortcut"
                      >
                        {{
                          recordingShortcut
                            ? "请按下新快捷键…（Esc 取消）"
                            : searchShortcutDisplay || "已禁用（点击录制）"
                        }}
                      </button>
                      <button
                        v-if="settingsStore.settings.searchShortcut"
                        type="button"
                        class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                        @click="disableSearchShortcut"
                      >
                        禁用
                      </button>
                      <button
                        v-if="settingsStore.settings.searchShortcut !== DEFAULT_SEARCH_SHORTCUT"
                        type="button"
                        class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--accent-blue)] hover:bg-[#EFE8D8]"
                        @click="resetSearchShortcut"
                      >
                        恢复默认
                      </button>
                    </div>
                  </div>
                  <div class="mt-2.5 flex flex-wrap items-center gap-1.5 border-t border-[var(--divider-light)] pt-2.5">
                    <span class="text-[11px] text-[var(--ink-muted)]">常用预设：</span>
                    <button
                      v-for="preset in SEARCH_SHORTCUT_PRESETS"
                      :key="preset"
                      type="button"
                      class="cursor-pointer rounded-full border px-2.5 py-0.5 font-sans text-[11.5px] font-semibold transition"
                      :class="
                        settingsStore.settings.searchShortcut === preset
                          ? 'border-[var(--card-dark)] bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                          : 'border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-secondary)] hover:bg-[#EFE8D8]'
                      "
                      @click="applyPresetShortcut(preset)"
                    >
                      {{ formatShortcutForDisplay(preset) }}
                    </button>
                  </div>
                  <p v-if="shortcutError" role="alert" class="mt-2 text-[11.5px] font-medium text-[var(--accent-red)]">
                    {{ shortcutError }}
                  </p>
                </section>
              </div>

              <div v-if="inTauri" class="settings-group">
                <div class="settings-group-title">软件更新</div>
                <section class="setting-row">
                  <div class="text-xs">
                    <strong class="text-[13.5px]">黑猫相册 v{{ updates.current }}</strong>
                    <p class="mt-0.5 text-[var(--ink-muted)]">启动时自动检查更新，之后每 6 小时检查一次</p>
                    <p v-if="updates.message" role="status" class="mt-1 break-all text-[var(--ink-secondary)]">{{ updates.message }}</p>
                    <button v-if="updates.message" type="button" class="mt-0.5 cursor-pointer text-[var(--accent-blue)] underline" @click="updates.openRelease">查看发布页</button>
                  </div>
                  <button
                    type="button"
                    class="shrink-0 cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-1 text-[11.5px] font-bold text-[var(--accent-red)] hover:opacity-90 disabled:opacity-60"
                    :disabled="updates.busy"
                    @click="updates.check()"
                  >
                    {{ updates.checking ? "检查中…" : updates.progress ? "更新中…" : "检查更新" }}
                  </button>
                  <button
                    type="button"
                    class="toggle-switch"
                    :class="{ on: updates.automatic }"
                    :aria-pressed="updates.automatic"
                    aria-label="自动检查更新"
                    @click="updates.toggle"
                  ></button>
                </section>
              </div>
            </template>

            <!-- ==================== 整理与浏览 ==================== -->
            <template v-else-if="activeTab === 'organize'">
              <div class="settings-group">
                <div class="settings-group-title">筛选与去重规则</div>
                <div class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">随机整理时跳过冷却期与已锁定照片</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      保留照片按 30 / 90 / 365 天冷却，永久锁定的照片永不推荐
                    </div>
                  </div>
                  <button
                    type="button"
                    class="toggle-switch"
                    :class="{ on: settingsStore.settings.scanUnreviewedOnly }"
                    :aria-pressed="settingsStore.settings.scanUnreviewedOnly"
                    @click="
                      settingsStore.updateSettings({
                        scanUnreviewedOnly: !settingsStore.settings.scanUnreviewedOnly
                      })
                    "
                  ></button>
                </div>

                <div class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">大视频筛选标准</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      点击右侧数字，设置「大视频」的最小文件大小
                    </div>
                  </div>
                  <button
                    type="button"
                    class="serif-num shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-1 text-[12.5px] font-bold text-[var(--accent-red)]"
                    @click="cycleThreshold"
                  >
                    {{ settingsStore.settings.largeVideoThresholdMb }} MB
                  </button>
                </div>

                <div class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">相似照片分组</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      越严格，分到同一组的照片就越相像
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1.5">
                    <div class="inline-flex shrink-0 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5">
                      <button
                        v-for="opt in similarityOptions"
                        :key="opt.key"
                        type="button"
                        class="shrink-0 whitespace-nowrap cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition"
                        :class="
                          settingsStore.settings.similarityLevel === opt.key
                            ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                            : 'text-[var(--ink-secondary)]'
                        "
                        @click="handleSelectSimilarity(opt.key)"
                      >
                        {{ opt.label }}
                      </button>
                    </div>
                    <button
                      v-if="inTauri && library.overview.totalCount > 0"
                      type="button"
                      :disabled="reclusterBusy"
                      class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
                      @click="handleRecluster"
                    >
                      {{ reclusterBusy ? "计算中" : "重新分组" }}
                    </button>
                  </div>
                </div>

                <div v-if="!inTauri" class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">智能分析照片</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      扫描时识别画面内容、截图文字和二维码，并为照片打分
                    </div>
                  </div>
                  <button
                    type="button"
                    class="toggle-switch"
                    :class="{ on: settingsStore.settings.enableVisionAi }"
                    :aria-pressed="settingsStore.settings.enableVisionAi"
                    @click="
                      settingsStore.updateSettings({
                        enableVisionAi: !settingsStore.settings.enableVisionAi
                      })
                    "
                  ></button>
                </div>
              </div>

              <div v-if="inTauri && settingsStore.supportsCloudThumbnails" class="settings-group">
                <div class="settings-group-title">原图与预览</div>
                <StudioSettings section="policy" @changed="storageRevision++" />
              </div>

              <div v-if="inTauri" class="settings-group">
                <div class="settings-group-title">个性化推荐</div>
                <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
                  <div class="flex items-start justify-between gap-3">
                    <div class="min-w-0">
                      <div class="flex flex-wrap items-center gap-2">
                        <strong class="text-[13.5px] font-bold text-[var(--ink-primary)]">智能清理偏好学习</strong>
                        <span class="inline-flex items-center rounded-full border border-[#DFD5C2] bg-[#F2ECE0] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ink-secondary)]">
                          {{ prefStageLabel }}
                        </span>
                      </div>
                      <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                        完全在本地统计保留与删除习惯，动态优化「AI 猜你想删」排序
                      </p>
                    </div>
                    <button
                      v-if="!confirmResetPref"
                      type="button"
                      class="shrink-0 whitespace-nowrap cursor-pointer rounded-[9px] border border-[#E5C8BE] bg-[#FAF0EC]/75 px-2.5 py-1 text-[11.5px] font-semibold text-[var(--accent-red)] transition hover:bg-[#FAF0EC] disabled:opacity-45"
                      :disabled="prefBusy || !prefStats || prefStats.totalSamples === 0"
                      @click="confirmResetPref = true"
                    >
                      {{ prefBusy ? "重置中…" : "重置偏好" }}
                    </button>
                  </div>

                  <div
                    v-if="confirmResetPref"
                    class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
                  >
                    <span class="font-medium text-[var(--accent-red)]">
                      清空全部偏好学习记录并恢复默认排序？（不会影响已锁定与冷却状态）
                    </span>
                    <div class="flex shrink-0 items-center gap-1.5">
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                        :disabled="prefBusy"
                        @click="confirmResetPref = false"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] bg-[var(--accent-red)] px-2.5 py-1 text-[11px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)] disabled:opacity-45"
                        :disabled="prefBusy"
                        @click="handleResetPrefModel"
                      >
                        {{ prefBusy ? "重置中…" : "确认重置" }}
                      </button>
                    </div>
                  </div>

                  <div v-if="prefStats" class="mt-2.5 rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2 text-[11.5px]">
                    <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-[var(--ink-secondary)]">
                      <span>已学习 <strong class="serif-num text-[var(--ink-primary)]">{{ prefStats.totalSamples }}</strong> 次（保留 {{ prefStats.sampleKeep }} · 删除 {{ prefStats.sampleDelete }}）</span>
                      <span>冷却中 <strong class="serif-num text-[var(--ink-primary)]">{{ prefStats.coolingCount }}</strong> 张</span>
                      <span>永久锁定 <strong class="serif-num text-[var(--ink-primary)]">{{ prefStats.lockedCount }}</strong> 张</span>
                    </div>
                    <div v-if="prefStats.topDeleteSignals.length || prefStats.topKeepSignals.length" class="mt-2 flex flex-wrap gap-1.5">
                      <span
                        v-for="sig in prefStats.topDeleteSignals"
                        :key="`del-${sig}`"
                        class="rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--accent-red)]"
                      >
                        倾向删 · {{ sig }}
                      </span>
                      <span
                        v-for="sig in prefStats.topKeepSignals"
                        :key="`keep-${sig}`"
                        class="rounded-full border border-[#CFE0C0] bg-[#EEF3E8] px-2 py-0.5 text-[10.5px] font-semibold text-[#476633]"
                      >
                        倾向留 · {{ sig }}
                      </span>
                    </div>
                  </div>
                </section>
              </div>
            </template>

            <!-- ==================== 智能搜图（仅 Tauri） ==================== -->
            <template v-else-if="activeTab === 'search' && inTauri">
              <section
                id="search-settings"
                tabindex="-1"
                class="flex flex-col gap-3 rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3 transition-shadow focus:outline-none"
                :class="{ 'section-highlight': highlightedSectionId === 'search-settings' }"
              >
                <div class="flex flex-wrap items-start justify-between gap-2">
                  <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-2">
                      <strong class="text-[13.5px] font-bold text-[var(--ink-primary)]">本地智能搜图</strong>
                      <span
                        class="inline-flex items-center rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                        :class="
                          searchStore.textModelStatus.installed
                            ? 'border-[#CFE0C0] bg-[#EEF3E8] text-[#476633]'
                            : 'border-[var(--card-border)] bg-[#F4EFE2] text-[var(--ink-muted)]'
                        "
                      >
                        {{ searchStore.textModelStatus.installed ? "文字与描述搜图已就绪" : "仅文字与标签" }}
                      </span>
                    </div>
                    <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      {{
                        searchShortcutDisplay
                          ? `当前快捷键 ${searchShortcutDisplay}，可随时搜索图内文字与中英文画面描述`
                          : "当前未绑定快捷键，可在顶栏搜索框检索图内文字与画面描述"
                      }}
                    </p>
                  </div>
                  <button
                    type="button"
                    class="shrink-0 cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-blue)] hover:bg-[#EFE8D8]"
                    @click="selectTab('general')"
                  >
                    修改快捷键
                  </button>
                </div>

                <!-- OCR 索引状态槽 -->
                <div class="rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2.5">
                  <template v-if="searchStore.ocrBackfillBusy">
                    <div class="flex items-center justify-between gap-2 text-[11.5px]" role="status">
                      <span class="font-semibold text-[var(--ink-primary)]">
                        {{ library.scanProgress.isRunning ? library.scanProgress.stageLabel : "正在准备图内文字识别…" }}
                      </span>
                      <div class="flex items-center gap-2">
                        <span v-if="library.scanProgress.total > 0" class="serif-num text-[11px] font-bold text-[var(--ink-secondary)]">
                          {{ library.scanProgress.processed.toLocaleString() }} / {{ library.scanProgress.total.toLocaleString() }} ({{ ocrBackfillPercent }}%)
                        </span>
                        <button
                          type="button"
                          class="cursor-pointer rounded-[7px] border border-[var(--card-border)] bg-[var(--card-light)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                          @click="library.cancelActiveScan()"
                        >
                          暂停
                        </button>
                      </div>
                    </div>
                    <div class="mt-1.5 h-[6px] overflow-hidden rounded-full bg-[#E5DEC9]">
                      <div
                        class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                        :class="{ 'animate-pulse': library.scanProgress.total === 0 }"
                        :style="{ width: `${library.scanProgress.total > 0 ? ocrBackfillPercent : 35}%` }"
                      ></div>
                    </div>
                  </template>
                  <template v-else>
                    <div class="flex items-center justify-between gap-2 text-[11.5px]">
                      <span class="font-semibold text-[var(--ink-primary)]">
                        {{ settingsStore.isWindows ? "图内文字识别（PP-OCRv4 离线引擎）" : "图内文字识别（系统自带，无需下载）" }}
                      </span>
                      <span class="serif-num font-bold text-[var(--ink-primary)]">
                        {{ searchStore.ocrStatus.indexedCount.toLocaleString() }} / {{ searchStore.ocrStatus.totalImages.toLocaleString() }} 张 ({{ ocrPercent }}%)
                      </span>
                    </div>
                    <div class="mt-1.5 h-[5px] overflow-hidden rounded-full bg-[#E5DEC9]">
                      <div
                        class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                        :style="{ width: `${ocrPercent}%` }"
                      ></div>
                    </div>
                    <div class="mt-2 flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] bg-[var(--card-dark)] px-2.5 py-1 text-[11px] font-bold text-[var(--ink-on-dark)] hover:opacity-90 disabled:opacity-45"
                        :disabled="searchStore.ocrBackfillBusy || library.scanProgress.isRunning || searchStore.ocrStatus.pendingLocalCount === 0 || (settingsStore.isWindows && !ocrModelStatus.installed)"
                        @click="searchStore.startOcrBackfill(true)"
                      >
                        优先索引截图文字
                      </button>
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-45"
                        :disabled="searchStore.ocrBackfillBusy || library.scanProgress.isRunning || searchStore.ocrStatus.pendingLocalCount === 0 || (settingsStore.isWindows && !ocrModelStatus.installed)"
                        @click="searchStore.startOcrBackfill(false)"
                      >
                        补建全库文字索引
                      </button>
                      <span v-if="settingsStore.isWindows && !ocrModelStatus.installed" class="text-[11px] text-[var(--accent-red)]">
                        请先在下方安装 PP-OCRv4 识别包
                      </span>
                      <span v-else class="text-[11px] text-[var(--ink-muted)]">
                        含文字 {{ searchStore.ocrStatus.withTextCount.toLocaleString() }} 张 · 待识别本地 {{ searchStore.ocrStatus.pendingLocalCount.toLocaleString() }} 张
                      </span>
                    </div>
                  </template>
                </div>

                <!-- 中英裁剪版 SigLIP 2 文本搜图包 -->
                <div class="rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2.5">
                  <div class="flex items-center justify-between gap-2 text-[11.5px]">
                    <span class="font-semibold text-[var(--ink-primary)]">中英文画面搜图扩展包</span>
                    <span class="text-[11px] text-[var(--ink-muted)]">
                      {{ searchStore.textModelStatus.installed ? "已安装 · 支持中英文" : "约 109 MB · 可选" }}
                    </span>
                  </div>
                  <p class="mt-1 text-[11px] text-[var(--ink-muted)]">
                    复用「增强内容分类」已完成的画面分析，无需重扫全库，输入「海边日落」「草坪上的猫」等日常描述即可找图。
                  </p>

                  <template v-if="searchStore.textModelBusy">
                    <div class="mt-2 flex items-center justify-between gap-2 text-[11.5px]" role="status">
                      <span class="font-semibold text-[var(--ink-primary)]">
                        {{ library.scanProgress.isRunning ? library.scanProgress.stageLabel : "正在处理搜图包…" }}
                      </span>
                      <div class="flex items-center gap-2">
                        <span v-if="library.scanProgress.total > 0" class="serif-num text-[11px] font-bold text-[var(--ink-secondary)]">
                          {{ formatBytes(library.scanProgress.processed) }} / {{ formatBytes(library.scanProgress.total) }} ({{ textDownloadPercent }}%)
                        </span>
                        <button
                          type="button"
                          class="cursor-pointer rounded-[7px] border border-[var(--card-border)] bg-[var(--card-light)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                          @click="library.cancelActiveScan()"
                        >
                          取消
                        </button>
                      </div>
                    </div>
                    <div class="mt-1.5 h-[6px] overflow-hidden rounded-full bg-[#E5DEC9]">
                      <div
                        class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                        :class="{ 'animate-pulse': library.scanProgress.total === 0 }"
                        :style="{ width: `${library.scanProgress.total > 0 ? textDownloadPercent : 35}%` }"
                      ></div>
                    </div>
                  </template>

                  <div
                    v-else-if="confirmRemoveTextModel"
                    class="mt-2 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
                  >
                    <span class="font-medium text-[var(--accent-red)]">
                      卸载中英文画面搜图扩展包？（已识别的文字索引与原图保留）
                    </span>
                    <div class="flex shrink-0 items-center gap-1.5">
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                        @click="confirmRemoveTextModel = false"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] bg-[var(--accent-red)] px-2.5 py-1 text-[11px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
                        @click="confirmRemoveTextModel = false; searchStore.manageTextModel('remove')"
                      >
                        确认卸载
                      </button>
                    </div>
                  </div>

                  <div v-else class="mt-2 flex flex-wrap items-center gap-1.5">
                    <button
                      v-if="!searchStore.textModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] bg-[var(--card-dark)] px-2.5 py-1 text-[11px] font-bold text-[var(--ink-on-dark)] hover:opacity-90 disabled:opacity-45"
                      :disabled="searchStore.textModelBusy || library.scanProgress.isRunning"
                      @click="searchStore.manageTextModel('download')"
                    >
                      下载并启用
                    </button>
                    <button
                      v-if="!searchStore.textModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-45"
                      :disabled="searchStore.textModelBusy || library.scanProgress.isRunning"
                      @click="handleImportTextModel"
                    >
                      离线导入
                    </button>
                    <button
                      v-if="!searchStore.textModelStatus.installed && searchStore.textModelStatus.releaseUrl"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-blue)] hover:bg-[#EFE8D8]"
                      @click="openLink(searchStore.textModelStatus.releaseUrl)"
                    >
                      下载离线包
                    </button>
                    <button
                      v-if="searchStore.textModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[#E5C8BE] bg-[#FAF0EC]/75 px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-red)] hover:bg-[#FAF0EC] disabled:opacity-45"
                      :disabled="searchStore.textModelBusy || library.scanProgress.isRunning"
                      @click="confirmRemoveTextModel = true"
                    >
                      卸载搜图包
                    </button>
                  </div>
                </div>

                <!-- Windows 端 PP-OCRv4 文字识别模型包管理 -->
                <div
                  v-if="inTauri && settingsStore.isWindows"
                  class="mt-2.5 rounded-[12px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-2.5"
                >
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <div class="flex items-center gap-2">
                      <span class="text-[12.5px] font-bold text-[var(--ink-primary)]">
                        Windows 图内文字识别包（PP-OCRv4）
                      </span>
                      <span
                        class="inline-flex items-center rounded-full border px-2 py-0.5 text-[10px] font-semibold"
                        :class="
                          ocrModelStatus.installed
                            ? 'border-[#CFE0C0] bg-[#EEF3E8] text-[#476633]'
                            : 'border-[var(--card-border)] bg-[#F4EFE2] text-[var(--ink-muted)]'
                        "
                      >
                        {{ ocrModelStatus.installed ? "已安装" : "未安装" }}
                      </span>
                    </div>
                  </div>
                  <p class="mt-1 text-[11px] leading-relaxed text-[var(--ink-muted)]">
                    支持中英文离线文字识别（约 14 MB），安装后即可在 Windows 端建立全库图内文字索引与灯箱文字提取。
                  </p>
                  <div v-if="ocrModelBusy" class="mt-2">
                    <div class="flex items-center justify-between gap-2 text-[11px] text-[var(--ink-secondary)]">
                      <span>{{ library.scanProgress.stageLabel || "正在处理 OCR 文字识别包…" }}</span>
                      <div class="flex items-center gap-2">
                        <span v-if="library.scanProgress.total > 0" class="serif-num font-bold">
                          {{ formatBytes(library.scanProgress.processed) }} / {{ formatBytes(library.scanProgress.total) }}
                        </span>
                        <button
                          type="button"
                          class="cursor-pointer rounded px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--accent-red)] hover:bg-black/5"
                          @click="library.cancelActiveScan()"
                        >
                          取消
                        </button>
                      </div>
                    </div>
                    <div class="mt-1 h-[5px] overflow-hidden rounded-full bg-[#E5DEC9]">
                      <div
                        class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                        :class="{ 'animate-pulse': library.scanProgress.total === 0 }"
                        :style="{ width: `${library.scanProgress.total > 0 ? semanticScanPercent : 35}%` }"
                      ></div>
                    </div>
                  </div>
                  <p v-if="ocrModelError" class="mt-1 text-[11px] text-[var(--accent-red)]">
                    {{ ocrModelError }}
                  </p>
                  <div
                    v-if="confirmRemoveOcrModel && ocrModelStatus.installed"
                    class="mt-2 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11px]"
                  >
                    <span class="font-medium text-[var(--accent-red)]">
                      卸载 PP-OCRv4 识别包？已提取的图内文字索引仍会保留。
                    </span>
                    <div class="flex items-center gap-1.5">
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)]"
                        @click="confirmRemoveOcrModel = false"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        class="cursor-pointer rounded-[8px] bg-[var(--accent-red)] px-2.5 py-1 text-[11px] font-bold text-[#FAF6EE]"
                        @click="confirmRemoveOcrModel = false; handleManageOcrModel('remove')"
                      >
                        确认卸载
                      </button>
                    </div>
                  </div>
                  <div v-else class="mt-2 flex flex-wrap items-center gap-1.5">
                    <button
                      v-if="!ocrModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] bg-[var(--card-dark)] px-2.5 py-1 text-[11px] font-bold text-[var(--ink-on-dark)] hover:opacity-90 disabled:opacity-45"
                      :disabled="ocrModelBusy || library.scanProgress.isRunning"
                      @click="handleManageOcrModel('download')"
                    >
                      {{ ocrModelBusy ? "正在下载…" : "下载并启用" }}
                    </button>
                    <button
                      v-if="!ocrModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8] disabled:opacity-45"
                      :disabled="ocrModelBusy || library.scanProgress.isRunning"
                      @click="handleManageOcrModel('import')"
                    >
                      离线导入
                    </button>
                    <button
                      v-if="!ocrModelStatus.installed && ocrModelStatus.releaseUrl"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-blue)] hover:bg-[#EFE8D8]"
                      @click="openLink(ocrModelStatus.releaseUrl)"
                    >
                      下载离线包
                    </button>
                    <button
                      v-if="ocrModelStatus.installed"
                      type="button"
                      class="cursor-pointer rounded-[8px] border border-[#E5C8BE] bg-[#FAF0EC]/75 px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-red)] hover:bg-[#FAF0EC] disabled:opacity-45"
                      :disabled="ocrModelBusy || library.scanProgress.isRunning"
                      @click="confirmRemoveOcrModel = true"
                    >
                      卸载识别包
                    </button>
                  </div>
                </div>
              </section>
            </template>

            <!-- ==================== AI 扩展包（仅 Tauri，用 v-show 保留上色包下载状态） ==================== -->
            <div v-if="inTauri" v-show="activeTab === 'models'" class="flex flex-col gap-4">
              <div class="settings-group">
                <div class="settings-group-title">基础分析</div>
                <div class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">智能分析照片</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      扫描时识别画面内容、截图文字和二维码，并为照片打分。重新扫描可补全「划一划」里的分类。
                    </div>
                  </div>
                  <button
                    type="button"
                    class="toggle-switch"
                    :class="{ on: settingsStore.settings.enableVisionAi }"
                    :aria-pressed="settingsStore.settings.enableVisionAi"
                    @click="
                      settingsStore.updateSettings({
                        enableVisionAi: !settingsStore.settings.enableVisionAi
                      })
                    "
                  ></button>
                </div>
              </div>

              <div class="settings-group">
                <div class="settings-group-title">离线扩展包</div>

                <section
                  id="classification-settings"
                  tabindex="-1"
                  class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3 transition-shadow focus:outline-none"
                  :class="{ 'section-highlight': highlightedSectionId === 'classification-settings' }"
                >
                  <div class="flex items-start justify-between gap-3">
                    <div class="min-w-0">
                      <div class="flex flex-wrap items-center gap-2">
                        <strong class="text-[13.5px] font-bold text-[var(--ink-primary)]">增强内容分类</strong>
                        <span
                          class="inline-flex items-center rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                          :class="
                            settingsStore.semantic.enabled
                              ? 'border-[#CFE0C0] bg-[#EEF3E8] text-[#476633]'
                              : settingsStore.semantic.installed
                                ? 'border-[#DFD5C2] bg-[#F2ECE0] text-[var(--ink-secondary)]'
                                : 'border-[var(--card-border)] bg-[#F4EFE2] text-[var(--ink-muted)]'
                          "
                        >
                          {{ settingsStore.semantic.enabled ? "已开启" : settingsStore.semantic.installed ? "已暂停" : "未安装" }}
                        </span>
                      </div>
                      <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                        本地识别 46 类画面内容，辅助查找相似与主题照片
                      </p>
                    </div>
                    <button
                      v-if="settingsStore.semantic.installed"
                      type="button"
                      class="toggle-switch mt-0.5"
                      :class="{
                        on: settingsStore.semantic.enabled,
                        'opacity-50 cursor-not-allowed': settingsStore.semanticBusy || library.scanProgress.isRunning
                      }"
                      :aria-pressed="settingsStore.semantic.enabled"
                      :disabled="settingsStore.semanticBusy || library.scanProgress.isRunning"
                      aria-label="开启或暂停增强内容分类"
                      @click="handleToggleSemantic"
                    ></button>
                  </div>

                  <div class="mt-2.5 rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2">
                    <template v-if="settingsStore.semanticBusy">
                      <div class="flex items-center justify-between gap-2 text-[11.5px]" role="status">
                        <span class="font-semibold text-[var(--ink-primary)]">
                          {{ library.scanProgress.isRunning ? library.scanProgress.stageLabel : "准备中…" }}
                        </span>
                        <div class="flex items-center gap-2">
                          <span v-if="library.scanProgress.total > 0" class="serif-num text-[11px] font-bold text-[var(--ink-secondary)]">
                            {{
                              library.scanProgress.stageLabel === "正在下载分类包"
                                ? `${formatBytes(library.scanProgress.processed)} / ${formatBytes(library.scanProgress.total)}`
                                : `${library.scanProgress.processed.toLocaleString()} / ${library.scanProgress.total.toLocaleString()}`
                            }}
                            ({{ semanticScanPercent }}%)
                          </span>
                          <button
                            type="button"
                            class="cursor-pointer rounded-[7px] border border-[var(--card-border)] bg-[var(--card-light)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                            @click="library.cancelActiveScan()"
                          >
                            取消
                          </button>
                        </div>
                      </div>
                      <div class="mt-1.5 h-[6px] overflow-hidden rounded-full bg-[#E5DEC9]">
                        <div
                          class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                          :class="{ 'animate-pulse': library.scanProgress.total === 0 }"
                          :style="{ width: `${library.scanProgress.total > 0 ? semanticScanPercent : 35}%` }"
                        ></div>
                      </div>
                    </template>

                    <template v-else-if="settingsStore.semantic.installed">
                      <div class="flex items-center justify-between gap-2 text-[11.5px]">
                        <span class="text-[var(--ink-secondary)]">已分析照片</span>
                        <span class="flex items-center gap-1.5">
                          <strong class="serif-num text-[var(--ink-primary)]">
                            {{ settingsStore.semantic.count.toLocaleString() }} / {{ settingsStore.semantic.total.toLocaleString() }} 张
                          </strong>
                          <span class="serif-num text-[11px] text-[var(--ink-muted)]">{{ semanticPercent }}%</span>
                        </span>
                      </div>
                      <div class="mt-1.5 h-[5px] overflow-hidden rounded-full bg-[#E5DEC9]">
                        <div
                          class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
                          :style="{ width: `${semanticPercent}%` }"
                        ></div>
                      </div>
                    </template>

                    <p v-else class="text-[11.5px] text-[var(--ink-secondary)]">
                      {{ settingsStore.isWindows ? "首次开启需下载约 80 MB 离线分类包，全程在本机运行。" : "首次开启需下载约 82 MB 离线分类包，全程在本地 Mac 运行。" }}
                    </p>
                  </div>

                  <template v-if="!settingsStore.semanticBusy">
                    <div
                      v-if="confirmRemove"
                      class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
                    >
                      <span class="font-medium text-[var(--accent-red)]">
                        移除内容分类扩展包及相关分类、相似搜索数据？原图保留。如需暂停，可只关闭开关。
                      </span>
                      <div class="flex shrink-0 items-center gap-1.5">
                        <button
                          type="button"
                          class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
                          @click="confirmRemove = false"
                        >
                          取消
                        </button>
                        <button
                          type="button"
                          class="cursor-pointer rounded-[8px] bg-[var(--accent-red)] px-2.5 py-1 text-[11px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
                          @click="confirmRemove = false; settingsStore.manageSemantic('remove')"
                        >
                          确认移除
                        </button>
                      </div>
                    </div>

                    <div v-else class="mt-2.5 flex flex-wrap items-center justify-between gap-2">
                      <div class="flex flex-wrap items-center gap-1.5">
                        <button
                          type="button"
                          class="cursor-pointer rounded-[9px] bg-[var(--card-dark)] px-3 py-1.5 text-[11.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90 disabled:opacity-50"
                          :disabled="library.scanProgress.isRunning"
                          @click="settingsStore.manageSemantic('enable')"
                        >
                          {{ !settingsStore.semantic.installed ? "下载并开启" : settingsStore.semantic.enabled ? "补全分类" : "开启并分类" }}
                        </button>
                        <button
                          v-if="!settingsStore.semantic.installed || settingsStore.semanticError"
                          type="button"
                          class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8] disabled:opacity-50"
                          :disabled="library.scanProgress.isRunning"
                          title="解压离线包后，选择解压得到的文件夹"
                          @click="settingsStore.manageSemantic('import')"
                        >
                          离线导入
                        </button>
                        <button
                          v-if="!settingsStore.semantic.installed || settingsStore.semanticError"
                          type="button"
                          class="inline-flex cursor-pointer items-center gap-1 rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--accent-blue)] transition hover:bg-[#EFE8D8]"
                          title="下载离线包，解压后即可导入"
                          @click="openLink(SIGLIP_DOWNLOAD_URL)"
                        >
                          <span>下载离线包</span>
                          <svg aria-hidden="true" width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                            <path d="M2 10 10 2M3.5 2H10v6.5" />
                          </svg>
                        </button>
                      </div>

                      <button
                        v-if="settingsStore.semantic.installed || settingsStore.semantic.count"
                        type="button"
                        class="cursor-pointer rounded-[9px] border border-[#E5C8BE] bg-[#FAF0EC]/75 px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--accent-red)] transition hover:bg-[#FAF0EC] disabled:opacity-50"
                        :disabled="library.scanProgress.isRunning"
                        @click="confirmRemove = true"
                      >
                        移除分类包
                      </button>
                    </div>
                  </template>

                  <p
                    v-if="settingsStore.semanticError"
                    role="alert"
                    class="mt-2 rounded-[9px] border border-[#E5C8BE] bg-[#FAF0EC] px-2.5 py-1.5 text-[11.5px] text-[var(--accent-red)]"
                  >
                    {{ settingsStore.semanticError }}
                  </p>
                </section>

                <div
                  class="rounded-[14px] transition-shadow"
                  :class="{ 'section-highlight': highlightedSectionId === 'paint-settings' }"
                >
                  <StudioSettings section="paint" @changed="storageRevision++" />
                </div>
              </div>
            </div>

            <!-- ==================== 存储与权限 ==================== -->
            <template v-if="activeTab === 'storage'">
              <div v-if="inTauri" class="settings-group">
                <div class="settings-group-title">空间与缓存</div>
                <StorageSettings :revision="storageRevision" />
              </div>

              <div class="settings-group">
                <div class="settings-group-title">权限与安全</div>
                <div v-if="inTauri && settingsStore.capabilities && settingsStore.supportsSystemPhotos" class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">系统相册访问权限</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      {{ photoKitStatusText(settingsStore.capabilities.bridge.photoKitAuthStatus) }}
                    </div>
                  </div>
                  <button
                    type="button"
                    class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
                    @click="handleRequestPhotoKit"
                  >
                    {{ settingsStore.capabilities.bridge.photoKitAuthStatus === 0 ? "允许访问" : "刷新权限" }}
                  </button>
                </div>

                <div class="setting-row">
                  <div>
                    <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">安全删除</div>
                    <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                      {{ settingsStore.supportsSystemPhotos ? "删除的文件会移到废纸篓，系统相册中的照片会移到「最近删除」" : "删除的文件会安全移入 Windows 回收站，随时可恢复" }}
                    </div>
                  </div>
                  <button
                    type="button"
                    class="toggle-switch on opacity-90"
                    aria-pressed="true"
                    disabled
                    title="安全删除始终开启"
                  ></button>
                </div>
              </div>

              <div v-if="library.cleanupLogs.length > 0" class="settings-group">
                <div class="settings-group-title">清理记录</div>
                <div class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] p-3.5">
                  <div class="mb-2 flex items-center justify-between text-[12px] font-bold text-[var(--ink-primary)]">
                    <span>最近清理记录</span>
                    <span class="serif-num text-[var(--accent-red)]">
                      累计释放 {{ formatBytes(library.overview.freedTotalBytes) }}
                    </span>
                  </div>
                  <div class="flex max-h-[160px] flex-col gap-1.5 overflow-y-auto text-[11.5px]">
                    <div
                      v-for="log in library.cleanupLogs.slice(0, 12)"
                      :key="log.id"
                      class="flex items-center justify-between gap-2 text-[var(--ink-secondary)]"
                    >
                      <span class="truncate">{{ log.filename }}</span>
                      <span class="shrink-0 text-[var(--ink-muted)]">
                        {{ formatBytes(log.fileSize) }} · {{ formatDateTime(log.cleanedAt) }}
                      </span>
                    </div>
                  </div>
                </div>
              </div>
            </template>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.settings-group {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.settings-group-title {
  padding: 0 2px;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.04em;
  color: var(--ink-muted);
}

.section-highlight {
  box-shadow: 0 0 0 2px rgba(169, 81, 64, 0.35), 0 6px 18px rgba(169, 81, 64, 0.12);
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  background: var(--card-light);
  border: 1px solid var(--card-border);
  border-radius: 14px;
}

.setting-row > :first-child {
  min-width: 0;
  flex: 1;
}

.toggle-switch {
  width: 42px;
  height: 24px;
  border-radius: 999px;
  background: #D6CEBE;
  border: none;
  position: relative;
  cursor: pointer;
  transition: background-color 0.2s ease;
  flex-shrink: 0;
}

.toggle-switch::after {
  content: "";
  position: absolute;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: #FCF9F2;
  top: 3px;
  left: 3px;
  transition: transform 0.2s ease;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
}

.toggle-switch.on {
  background: var(--accent-red);
}

.toggle-switch.on::after {
  transform: translateX(18px);
}
</style>
