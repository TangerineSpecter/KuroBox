<script setup lang="ts">
import { computed, ref } from "vue";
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
import type { SimilarityLevel } from "@/types/media";
import { formatBytes, formatDateTime, photoKitStatusText } from "@/utils/format";

const settingsStore = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();

const updates = useUpdaterStore();
const inTauri = isTauriRuntime();
const reclusterBusy = ref(false);
const confirmRemove = ref(false);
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

function swatchBackground(opt: AppIconBackdropOption): string {
  const stops = opt.stops.map((s) => `${s.color} ${s.offset}`).join(", ");
  return `linear-gradient(135deg, ${stops})`;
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
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">随机整理时跳过已保留的照片</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                关闭后，标记为保留的照片也会再次出现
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

          <section v-if="inTauri" class="rounded-2xl border border-[var(--card-border)] bg-[var(--card-light)] p-3.5 text-xs">
            <div class="flex items-center justify-between gap-2">
              <strong class="text-[13.5px]">增强内容分类</strong>
              <span class="text-[var(--ink-secondary)]">{{ settingsStore.semantic.enabled ? "已开启" : "未开启" }}</span>
            </div>
            <p class="mt-1 leading-5 text-[var(--ink-muted)]">
              在这台 Mac 上识别 46 类内容，帮你找到相似照片。<br />
              {{ settingsStore.semantic.installed ? "已分析 " + settingsStore.semantic.count + " / " + settingsStore.semantic.total + " 张" : "首次使用需下载约 82 MB 的分类包" }}
            </p>
            <div v-if="settingsStore.semanticBusy" class="mt-2 flex items-center gap-2" role="status">
              <span>{{ library.scanProgress.isRunning ? library.scanProgress.stageLabel : "准备中" }}</span>
              <progress v-if="library.scanProgress.total" class="min-w-0 flex-1" :max="library.scanProgress.total" :value="library.scanProgress.processed" />
              <button type="button" class="cursor-pointer" @click="library.cancelActiveScan()">取消</button>
            </div>
            <div v-else-if="confirmRemove" class="mt-2 flex items-center gap-3">
              <span>移除分类包并清除增强分类结果？原图会保留。</span>
              <button type="button" class="cursor-pointer" @click="confirmRemove = false">取消</button>
              <button type="button" class="cursor-pointer text-[var(--accent-red)]" @click="confirmRemove = false; settingsStore.manageSemantic('remove')">确认移除</button>
            </div>
            <div v-else class="mt-2 flex flex-wrap items-center gap-3">
              <button type="button" class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3 py-1.5 font-bold text-[var(--ink-on-dark)] disabled:opacity-50"
                :disabled="library.scanProgress.isRunning" @click="settingsStore.manageSemantic('enable')">
                {{ !settingsStore.semantic.installed ? "下载并开启" : settingsStore.semantic.enabled ? "补全分类" : "开启并分类" }}
              </button>
              <button v-if="!settingsStore.semantic.installed || settingsStore.semanticError" type="button" class="cursor-pointer" :disabled="library.scanProgress.isRunning" title="解压离线包后，选择解压得到的文件夹" @click="settingsStore.manageSemantic('import')">离线导入</button>
              <button
                v-if="!settingsStore.semantic.installed || settingsStore.semanticError"
                type="button"
                class="inline-flex cursor-pointer items-center gap-1 text-[var(--accent-blue)] hover:underline"
                title="下载离线包，解压后即可导入"
                @click="openLink(SIGLIP_DOWNLOAD_URL)"
              >
                下载离线包
                <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M2 10 10 2M3.5 2H10v6.5"/>
                </svg>
              </button>
              <button v-if="settingsStore.semantic.enabled" type="button" class="cursor-pointer" :disabled="library.scanProgress.isRunning" @click="settingsStore.manageSemantic('disable')">暂停自动分类</button>
              <button v-if="settingsStore.semantic.installed || settingsStore.semantic.count" type="button" class="ml-auto cursor-pointer text-[var(--accent-red)]" :disabled="library.scanProgress.isRunning" @click="confirmRemove = true">移除分类包</button>
            </div>
            <p v-if="settingsStore.semanticError" role="alert" class="mt-2 text-[var(--accent-red)]">{{ settingsStore.semanticError }}</p>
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
          <div v-if="inTauri" class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">缩略图缓存</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                已缓存 {{ settingsStore.thumbCacheStats.fileCount }} 张 ·
                {{ formatBytes(settingsStore.thumbCacheStats.totalBytes) }}
              </div>
              <div
                v-if="settingsStore.capabilities?.thumbCacheDir"
                class="mt-1 cursor-text select-text break-all text-[11.5px] text-[var(--ink-secondary)]"
              >
                缓存目录：<span class="select-all">{{ settingsStore.capabilities.thumbCacheDir }}</span>
              </div>
            </div>
            <button
              type="button"
              class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
              @click="handleClearCache"
            >
              清空缓存
            </button>
          </div>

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
