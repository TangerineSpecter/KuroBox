<script setup lang="ts">
import { ref } from "vue";
import { isTauriRuntime } from "@/api/tauri";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { SimilarityLevel } from "@/types/media";
import { formatBytes, formatDateTime, photoKitStatusText } from "@/utils/format";

const settingsStore = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();

const inTauri = isTauriRuntime();
const reclusterBusy = ref(false);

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
                扫描时调用 NPU 复合推理（768d 特征向量、美学分、isUtility 与二维码 OCR）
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
          class="flex items-center justify-between border-t border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-3.5"
        >
          <button
            type="button"
            class="shrink-0 whitespace-nowrap cursor-pointer rounded-[12px] border border-[var(--card-border)] bg-transparent px-3.5 py-2 text-[13px] font-semibold text-[var(--ink-secondary)] hover:bg-[#F4EFE2]"
            @click="handleResetIndex"
          >
            {{ inTauri ? "清空本地索引" : "恢复初始示例数据" }}
          </button>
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
