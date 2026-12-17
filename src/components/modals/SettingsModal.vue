<script setup lang="ts">
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { SimilarityLevel } from "@/types/media";
import { photoKitStatusText } from "@/utils/format";

const settingsStore = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();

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

async function handleResetDemo() {
  library.resetDemoData();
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
        class="flex max-h-[85vh] w-full max-w-[480px] flex-col overflow-hidden rounded-[24px] border border-[var(--card-border)] bg-[var(--bg-paper)] shadow-[0_22px_48px_rgba(20,18,14,0.28)]"
      >
        <div
          class="flex items-center justify-between border-b border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-4"
        >
          <div>
            <div class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">
              黑猫相册 · 偏好设置
            </div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
              整理策略、相似度档位与 macOS 原生引擎状态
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
                点击切换单项归入「大视频」的体积标准
              </div>
            </div>
            <button
              type="button"
              class="serif-num cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-1 text-[12.5px] font-bold text-[var(--accent-red)]"
              @click="cycleThreshold"
            >
              {{ settingsStore.settings.largeVideoThresholdMb }} MB
            </button>
          </div>

          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">相似照片判定档位</div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                控制 dHash 汉明距离与聚类灵敏度
              </div>
            </div>
            <div class="inline-flex rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5">
              <button
                v-for="opt in similarityOptions"
                :key="opt.key"
                type="button"
                class="cursor-pointer rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition"
                :class="
                  settingsStore.settings.similarityLevel === opt.key
                    ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                    : 'text-[var(--ink-secondary)]'
                "
                @click="settingsStore.updateSettings({ similarityLevel: opt.key })"
              >
                {{ opt.label }}
              </button>
            </div>
          </div>

          <div class="setting-row">
            <div>
              <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">
                启用 Apple Silicon Vision AI 分析
              </div>
              <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
                扫描时调用 NPU 复合推理（美学分、isUtility 工具图与二维码）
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

          <!-- macOS 原生能力诊断信息 -->
          <div
            v-if="settingsStore.capabilities"
            class="mt-1 rounded-[14px] border border-[var(--card-border)] bg-[#EFE9DA] p-3 text-[11.5px] text-[var(--ink-secondary)]"
          >
            <div class="mb-1.5 font-bold text-[var(--ink-primary)]">macOS 原生引擎诊断</div>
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
            class="cursor-pointer rounded-[12px] border border-[var(--card-border)] bg-transparent px-3.5 py-2 text-[13px] font-semibold text-[var(--ink-secondary)] hover:bg-[#F4EFE2]"
            @click="handleResetDemo"
          >
            恢复初始示例数据
          </button>
          <button
            type="button"
            class="cursor-pointer rounded-[12px] bg-[var(--card-dark)] px-4 py-2 text-[13.5px] font-bold text-[var(--ink-on-dark)] hover:opacity-90"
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
