<script setup lang="ts">
import { ref } from "vue";
import { isTauriRuntime, openExternalUrl } from "@/api/tauri";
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
const SIGLIP_DOWNLOAD_URL = "https://huggingface.co/Crjstobal/siglip2-base-patch16-256-coreml/tree/29d54f0126e84c6dd21cd20126fdd0e5e6c226dc/SigLIPImage.mlpackage";
const GITHUB_REPO_URL = "https://github.com/TangerineSpecter/KuroBox";

const thresholds = [100, 300, 500, 1024];
const similarityOptions: Array<{ key: SimilarityLevel; label: string }> = [
  { key: "strict", label: "严格" },
  { key: "standard", label: "标准" },
  { key: "loose", label: "宽松" }
];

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
  library.showToast("已清空本地缩略图磁盘缓存");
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
              整理策略、相似度档位、缓存管理与 macOS 原生引擎诊断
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
              <p class="mt-1 text-[var(--ink-muted)]">自动检查更新 · 启动后及每 6 小时访问 GitHub</p>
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
          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">仅扫描未整理照片</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                随机整理时自动跳过已标记保留的项目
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
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">大视频提醒阈值</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                点击切换单项归入「大视频」的体积标准（实时刷新统计）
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
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">相似照片判定档位</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                控制 dHash 汉明距离与 FeaturePrint 余弦阈值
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
                {{ reclusterBusy ? "计算中" : "重算聚类" }}
              </button>
            </div>
          </div>

          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">
                启用 Apple Silicon Vision AI 分析
              </div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                扫描时识别画面、截图文字与二维码，并进行美学评分。开启后重新扫描可补齐「划一划」分类。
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
              <strong class="text-[13.5px]">增强内容分类 · SigLIP 2</strong>
              <span class="text-[var(--ink-secondary)]">{{ settingsStore.semantic.enabled ? "已开启" : "未开启" }}</span>
            </div>
            <p class="mt-1 leading-5 text-[var(--ink-muted)]">
              本地识别 46 类内容，支持找相似 ·
              {{ settingsStore.semantic.installed ? "已编码 " + settingsStore.semantic.count + " / " + settingsStore.semantic.total + " 张" : "约 89 MiB" }}
            </p>
            <div v-if="settingsStore.semanticBusy" class="mt-2 flex items-center gap-2" role="status">
              <span>{{ library.scanProgress.isRunning ? library.scanProgress.stageLabel : "准备中" }}</span>
              <progress v-if="library.scanProgress.total" class="min-w-0 flex-1" :max="library.scanProgress.total" :value="library.scanProgress.processed" />
              <button type="button" class="cursor-pointer" @click="library.cancelActiveScan()">取消</button>
            </div>
            <div v-else-if="confirmRemove" class="mt-2 flex items-center gap-3">
              <span>移除模型、向量和增强标签？原图会保留。</span>
              <button type="button" class="cursor-pointer" @click="confirmRemove = false">取消</button>
              <button type="button" class="cursor-pointer text-[var(--accent-red)]" @click="confirmRemove = false; settingsStore.manageSemantic('remove')">确认移除</button>
            </div>
            <div v-else class="mt-2 flex flex-wrap items-center gap-3">
              <button type="button" class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3 py-1.5 font-bold text-[var(--ink-on-dark)] disabled:opacity-50"
                :disabled="library.scanProgress.isRunning" @click="settingsStore.manageSemantic('enable')">
                {{ !settingsStore.semantic.installed ? "下载并开启" : settingsStore.semantic.enabled ? "校验并补齐分类" : "开启并分类" }}
              </button>
              <button v-if="!settingsStore.semantic.installed || settingsStore.semanticError" type="button" class="cursor-pointer" :disabled="library.scanProgress.isRunning" title="选择包含 SigLIPImage.mlpackage 的文件夹" @click="settingsStore.manageSemantic('import')">离线导入</button>
              <button
                v-if="!settingsStore.semantic.installed || settingsStore.semanticError"
                type="button"
                class="inline-flex cursor-pointer items-center gap-1 text-[var(--accent-blue)] hover:underline"
                title="在 Hugging Face 下载完整的 SigLIPImage.mlpackage 文件夹"
                @click="openLink(SIGLIP_DOWNLOAD_URL)"
              >
                离线下载
                <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M2 10 10 2M3.5 2H10v6.5"/>
                </svg>
              </button>
              <button v-if="settingsStore.semantic.enabled" type="button" class="cursor-pointer" :disabled="library.scanProgress.isRunning" @click="settingsStore.manageSemantic('disable')">暂停自动分类</button>
              <button v-if="settingsStore.semantic.installed || settingsStore.semantic.count" type="button" class="ml-auto cursor-pointer text-[var(--accent-red)]" :disabled="library.scanProgress.isRunning" @click="confirmRemove = true">移除模型</button>
            </div>
            <p v-if="settingsStore.semanticError" role="alert" class="mt-2 text-[var(--accent-red)]">{{ settingsStore.semanticError }}</p>
          </section>

          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">删除移入系统废纸篓 / 最近删除</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                安全防误删红线：支持 30 天内恢复，绝不静默永久删除
              </div>
            </div>
            <button
              type="button"
              class="toggle-switch on opacity-90"
              aria-pressed="true"
              disabled
              title="安全删除红线默认锁定开启"
            ></button>
          </div>

          <!-- 缩略图缓存管理 -->
          <div v-if="inTauri" class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">本地缩略图磁盘缓存</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                已缓存 {{ settingsStore.thumbCacheStats.fileCount }} 张 ·
                {{ formatBytes(settingsStore.thumbCacheStats.totalBytes) }}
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
              <span>最近清理日志（已移入废纸篓 / 最近删除）</span>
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

          <!-- macOS 原生能力诊断信息 -->
          <div
            v-if="settingsStore.capabilities"
            class="mt-0.5 rounded-[14px] border border-[var(--card-border)] bg-[#EFE9DA] p-3 text-[11.5px] text-[var(--ink-secondary)]"
          >
            <div class="mb-1.5 flex items-center justify-between">
              <span class="font-bold text-[var(--ink-primary)]">macOS 原生引擎诊断</span>
              <button
                v-if="inTauri"
                type="button"
                class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[#D4C8B1] bg-[#FCF9F2] px-2.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#F4EFE2]"
                @click="handleRequestPhotoKit"
              >
                请求/刷新相册权限
              </button>
            </div>
            <div class="grid grid-cols-2 gap-y-1">
              <span>系统版本：macOS {{ settingsStore.capabilities.bridge.osVersion }}</span>
              <span>架构：{{ settingsStore.capabilities.arch }}</span>
              <span>Swift Bridge：v{{ settingsStore.capabilities.bridge.bridgeVersion }}</span>
              <span>
                Vision 美学 V15：{{
                  settingsStore.capabilities.bridge.supportsAestheticsV15 ? "已就绪" : "降级"
                }}
              </span>
              <span class="col-span-2">
                系统相册权限：{{
                  photoKitStatusText(settingsStore.capabilities.bridge.photoKitAuthStatus)
                }}
              </span>
              <span class="col-span-2 truncate">
                缩略图缓存：{{ settingsStore.capabilities.thumbCacheDir }}
              </span>
            </div>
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
              {{ inTauri ? "清空本地索引" : "恢复初始示例数据" }}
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
