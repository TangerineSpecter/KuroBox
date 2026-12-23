<script setup lang="ts">
import StudioSettings from "@/components/gallery/StudioSettings.vue";
import { computed, ref, watch } from "vue";
import {
  fetchPreferenceModelStats,
  invokeResetPreferenceModel,
  invokeRevealInFinder
} from "@/api/commands";
import { isTauriRuntime, openExternalUrl } from "@/api/tauri";
import AppLogoIcon from "@/components/common/AppLogoIcon.vue";
import {
  APP_ICON_BACKDROP_OPTIONS,
  APP_ICON_OPTIONS,
  type AppIconBackdropOption,
  type AppIconOption
} from "@/components/common/appIcons";
import { useUpdaterStore } from "@/stores/updater";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { PreferenceModelStatsDto, SimilarityLevel } from "@/types/media";
import { formatBytes, formatDateTime, photoKitStatusText } from "@/utils/format";

const settingsStore = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();

const updates = useUpdaterStore();
const inTauri = isTauriRuntime();
const reclusterBusy = ref(false);
const confirmRemove = ref(false);
const prefStats = ref<PreferenceModelStatsDto | null>(null);
const prefBusy = ref(false);
const confirmResetPref = ref(false);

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
    library.showToast("已重置智能清理偏好模型");
  } catch (err) {
    library.showToast(`重置失败：${String(err)}`);
  } finally {
    prefBusy.value = false;
  }
}

watch(
  () => settingsStore.settingsModalOpen,
  (open) => {
    confirmResetPref.value = false;
    if (open) void loadPrefStats();
  },
  { immediate: true }
);
const SIGLIP_DOWNLOAD_URL = "https://github.com/TangerineSpecter/KuroBox/releases/download/siglip2-int8-v1/SigLIP2-offline.zip";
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

const currentIconSummary = computed(() => {
  if (settingsStore.settings.appIcon === "viewfinder-paper") {
    return currentIconOption.value.name;
  }
  return `${currentIconOption.value.shortName} · ${currentBackdropOption.value.name}`;
});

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

const displayThumbCacheDir = computed(() => {
  const dir = settingsStore.capabilities?.thumbCacheDir ?? "";
  return dir.replace(/^\/Users\/[^/]+(?=\/|$)/, "~");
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

async function handleCopyCacheDir() {
  const dir = settingsStore.capabilities?.thumbCacheDir;
  if (!dir) return;
  try {
    await navigator.clipboard.writeText(dir);
    library.showToast("已复制缓存目录路径");
  } catch (err) {
    library.showToast(`复制失败：${String(err)}`);
  }
}

async function handleRevealCacheDir() {
  const dir = settingsStore.capabilities?.thumbCacheDir;
  if (!dir) return;
  try {
    await invokeRevealInFinder(dir);
  } catch (err) {
    library.showToast(`无法打开访达：${String(err)}`);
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

async function handleClearCache() {
  await settingsStore.clearThumbCache();
  library.showToast("已清空缩略图缓存");
}

async function handleResetIndex() {
  await library.resetLibraryIndex();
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
      @click.self="settingsStore.closeSettings"
    >
      <div
        class="flex max-h-[86vh] w-full max-w-[560px] flex-col overflow-hidden rounded-[24px] border border-[var(--card-border)] bg-[var(--bg-paper)] shadow-[0_22px_48px_rgba(20,18,14,0.28)]"
      >
        <div
          class="flex items-center justify-between border-b border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-4"
        >
          <div>
            <div class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">
              黑猫相册 · 偏好设置
            </div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
              设置照片整理方式，管理存储空间和相册权限
            </div>
          </div>
          <button
            type="button"
            class="circle-btn"
            style="width: 32px; height: 32px"
            aria-label="关闭设置"
            @click="settingsStore.closeSettings"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
        </div>

        <div class="flex flex-1 flex-col gap-2.5 overflow-y-auto px-5 py-4">
          <section v-if="inTauri" class="setting-row">
            <div class="text-xs">
              <strong class="text-[13.5px]">黑猫相册 v{{ updates.current }}</strong>
              <p class="mt-1 text-[var(--ink-muted)]">启动时自动检查更新，之后每 6 小时检查一次</p>
              <p v-if="updates.message" role="status" class="mt-1 break-all">{{ updates.message }}</p>
              <button v-if="updates.message" class="cursor-pointer underline" @click="updates.openRelease">查看发布页</button>
            </div>
            <button class="cursor-pointer text-xs font-bold text-[var(--accent-red)] disabled:opacity-60"
              :disabled="updates.busy" @click="updates.check()">
              {{ updates.checking ? "检查中…" : updates.progress ? "更新中…" : "检查更新" }}
            </button>
            <button class="toggle-switch" :class="{ on: updates.automatic }" :aria-pressed="updates.automatic"
              aria-label="自动检查更新" @click="updates.toggle"></button>
          </section>
          <!-- 图标设置 -->
          <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
            <div class="flex items-center justify-between gap-2">
              <div>
                <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">图标设置</div>
                <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                  切换侧边栏与程序坞（Dock）应用图标，选择后立即生效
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
                点击右侧数字，设置「大视频」的最小文件大小。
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
                越严格，分到同一组的照片就越相像。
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

          <StudioSettings v-if="inTauri" />
          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">
                智能分析照片
              </div>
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

          <section v-if="inTauri" class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
            <!-- 标题与开关 -->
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

            <!-- 内嵌状态与进度槽 -->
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
                首次开启需下载约 82 MB 离线分类包，全程在本地 Mac 运行。
              </p>
            </div>

            <!-- 操作栏 -->
            <template v-if="!settingsStore.semanticBusy">
              <div
                v-if="confirmRemove"
                class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
              >
                <span class="font-medium text-[var(--accent-red)]">
                  移除分类包并清除增强分类结果？（原图保留）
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

          <section v-if="inTauri" class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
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

          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">安全删除</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                删除的文件会移到废纸篓，系统相册中的照片会移到「最近删除」。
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

          <!-- 缩略图缓存管理 -->
          <section v-if="inTauri" class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
            <div class="flex items-center justify-between gap-3">
              <div class="min-w-0">
                <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">缩略图缓存</div>
                <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                  已缓存
                  <strong class="serif-num font-bold text-[var(--ink-primary)]">
                    {{ settingsStore.thumbCacheStats.fileCount.toLocaleString() }}
                  </strong>
                  张 · 占用
                  <strong class="serif-num font-bold text-[var(--accent-red)]">
                    {{ formatBytes(settingsStore.thumbCacheStats.totalBytes) }}
                  </strong>
                </div>
              </div>
              <button
                type="button"
                class="shrink-0 whitespace-nowrap cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:border-[#D9B8AE] hover:bg-[#FAF0EC] hover:text-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45"
                :disabled="settingsStore.thumbCacheStats.fileCount === 0 && settingsStore.thumbCacheStats.totalBytes === 0"
                @click="handleClearCache"
              >
                清空缓存
              </button>
            </div>

            <div
              v-if="settingsStore.capabilities?.thumbCacheDir"
              class="mt-2.5 flex items-center justify-between gap-2 rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-2.5 py-1.5"
            >
              <div class="flex min-w-0 flex-1 items-center gap-1.5" :title="settingsStore.capabilities.thumbCacheDir">
                <svg
                  class="shrink-0 text-[var(--ink-muted)]"
                  width="13"
                  height="13"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  aria-hidden="true"
                >
                  <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
                </svg>
                <span class="truncate font-mono text-[11px] text-[var(--ink-secondary)] select-all">
                  {{ displayThumbCacheDir }}
                </span>
              </div>
              <div class="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  class="cursor-pointer rounded-[6px] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] transition hover:bg-[#EAE2D1] hover:text-[var(--ink-primary)]"
                  @click="handleCopyCacheDir"
                >
                  复制
                </button>
                <button
                  type="button"
                  class="cursor-pointer rounded-[6px] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] transition hover:bg-[#EAE2D1] hover:text-[var(--ink-primary)]"
                  @click="handleRevealCacheDir"
                >
                  打开目录
                </button>
              </div>
            </div>
          </section>

          <!-- 最近安全清理历史 -->
          <div
            v-if="library.cleanupLogs.length > 0"
            class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] p-3"
          >
            <div class="mb-2 flex items-center justify-between text-[12px] font-bold text-[var(--ink-primary)]">
              <span>最近清理记录</span>
              <span class="serif-num text-[var(--accent-red)]">
                累计释放 {{ formatBytes(library.overview.freedTotalBytes) }}
              </span>
            </div>
            <div class="flex max-h-[110px] flex-col gap-1 overflow-y-auto text-[11px]">
              <div
                v-for="log in library.cleanupLogs.slice(0, 6)"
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

          <div v-if="inTauri && settingsStore.capabilities" class="setting-row">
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
        </div>

        <div
          class="flex items-center justify-between gap-2 border-t border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-3.5"
        >
          <div class="flex items-center gap-2">
            <button
              type="button"
              class="shrink-0 whitespace-nowrap cursor-pointer rounded-[12px] border border-[var(--card-border)] bg-transparent px-3.5 py-2 text-[13px] font-semibold text-[var(--ink-secondary)] hover:bg-[#F4EFE2]"
              @click="handleResetIndex"
            >
              {{ inTauri ? "清空扫描记录" : "恢复初始示例数据" }}
            </button>
            <button
              type="button"
              class="inline-flex shrink-0 whitespace-nowrap cursor-pointer items-center gap-1.5 rounded-[12px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-2 text-[13px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8]"
              title="访问黑猫相册 GitHub 仓库"
              @click="openLink(GITHUB_REPO_URL)"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                <path
                  d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z"
                />
              </svg>
              <span>GitHub</span>
              <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="opacity-65">
                <path d="M7 17L17 7M9 7h8v8" />
              </svg>
            </button>
          </div>
          <button
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-[12px] bg-[var(--card-dark)] px-4 py-2 text-[13.5px] font-bold text-[var(--ink-on-dark)] hover:opacity-90"
            @click="settingsStore.closeSettings"
          >
            完成
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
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
