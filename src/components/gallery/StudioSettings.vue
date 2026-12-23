<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useStudio, type Action } from "@/api/studio";
import { useSettingsStore } from "@/stores/settings";
import { formatBytes } from "@/utils/format";
import { openExternalUrl } from "@/api/tauri";
import type { AppSettings } from "@/types/media";

const MODEL_PAGE_URL =
  "https://huggingface.co/PianoNic/ColorUNet-Manga-61M/tree/effe966e86dcdb563dbdb9bf071a8991d5ccd26e/onnx";

const originalPolicyOptions: Array<{
  value: AppSettings["originalPolicy"];
  label: string;
}> = [
  { value: "manual", label: "手动加载" },
  { value: "zoom", label: "放大时加载" },
  { value: "view", label: "查看大图时加载" },
  { value: "offline", label: "仅本地资源" }
];

const cacheSizeOptions = [
  { value: 512, label: "512 MB" },
  { value: 1024, label: "1 GB" },
  { value: 4096, label: "4 GB" }
];

const cacheDaysOptions = [
  { value: 1, label: "1 天" },
  { value: 7, label: "7 天" },
  { value: 30, label: "30 天" }
];

const store = useSettingsStore();
const { refresh, status, message, run, busy, cancel } = useStudio(null);
const reference = ref(true);
const confirmRemove = ref(false);
const activeScope = ref<"model" | "cache" | null>(null);

const currentCacheMb = computed(() => store.settings.studioCacheMb || 1024);
const currentCacheDays = computed(() => store.settings.studioDays || 7);

const progressPercent = computed<number | null>(() => {
  const match = /(\d+)%$/.exec(message.value.trim());
  if (!match) return null;
  return Math.max(0, Math.min(100, Number(match[1])));
});

onMounted(refresh);

async function runAction(
  scope: "model" | "cache",
  action: Action,
  args: Record<string, unknown> = {}
) {
  activeScope.value = scope;
  await run(action, args);
}

function setOriginalPolicy(value: AppSettings["originalPolicy"]) {
  if (store.settings.originalPolicy === value) return;
  void store.updateSettings({ originalPolicy: value });
}

function setCacheMb(value: number) {
  if (currentCacheMb.value === value) return;
  void store.updateSettings({ studioCacheMb: value });
}

function setCacheDays(value: number) {
  if (currentCacheDays.value === value) return;
  void store.updateSettings({ studioDays: value });
}

function openModelPage() {
  void openExternalUrl(MODEL_PAGE_URL);
}
</script>

<template>
  <div class="flex flex-col gap-2.5">
    <!-- iCloud 原图加载 -->
    <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
      <div>
        <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">iCloud 原图加载</div>
        <p class="mt-0.5 text-[11.5px] leading-relaxed text-[var(--ink-muted)]">
          扫描不请求原图。仅本地模式也会停止从 iCloud 获取新的预览图。需要永久保留时，请用「原片另存为」。
        </p>
      </div>
      <div
        class="mt-2.5 grid grid-cols-2 gap-0.5 rounded-[12px] border border-[var(--card-border)] bg-[#F4EFE2] p-0.5 sm:grid-cols-4 sm:rounded-full"
        role="radiogroup"
        aria-label="iCloud 原图加载"
      >
        <button
          v-for="opt in originalPolicyOptions"
          :key="opt.value"
          type="button"
          role="radio"
          :aria-checked="store.settings.originalPolicy === opt.value"
          class="cursor-pointer whitespace-nowrap rounded-full px-2 py-1 text-[11.5px] font-semibold transition"
          :class="
            store.settings.originalPolicy === opt.value
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
          "
          @click="setOriginalPolicy(opt.value)"
        >
          {{ opt.label }}
        </button>
      </div>
    </section>

    <!-- 漫画上色 · ColorUNet -->
    <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
      <div class="flex items-start justify-between gap-3">
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <strong class="text-[13.5px] font-bold text-[var(--ink-primary)]">漫画上色 · ColorUNet</strong>
            <span
              class="inline-flex items-center rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
              :class="
                status?.installed && status.encoder
                  ? 'border-[#CFE0C0] bg-[#EEF3E8] text-[#476633]'
                  : status?.installed
                    ? 'border-[#DFD5C2] bg-[#F2ECE0] text-[var(--ink-secondary)]'
                    : 'border-[var(--card-border)] bg-[#F4EFE2] text-[var(--ink-muted)]'
              "
            >
              {{
                status?.installed
                  ? status.encoder
                    ? "已安装 · 含参考封面"
                    : "已安装基础包"
                  : "未安装"
              }}
            </span>
          </div>
          <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            本地离线为黑白漫画自动上色，所有图片均在本机处理
          </p>
        </div>
      </div>

      <!-- 内嵌暖色槽 -->
      <div class="mt-2.5 rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2.5">
        <template v-if="busy && activeScope === 'model'">
          <div class="flex items-center justify-between gap-2 text-[11.5px]" role="status">
            <span class="min-w-0 truncate font-semibold text-[var(--ink-primary)]">
              {{ message || "正在处理…" }}
            </span>
            <button
              type="button"
              class="shrink-0 cursor-pointer rounded-[7px] border border-[var(--card-border)] bg-[var(--card-light)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
              @click="cancel"
            >
              取消
            </button>
          </div>
          <div class="mt-1.5 h-[6px] overflow-hidden rounded-full bg-[#E5DEC9]">
            <div
              class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
              :class="{ 'animate-pulse': progressPercent === null }"
              :style="{ width: `${progressPercent ?? 35}%` }"
            ></div>
          </div>
        </template>

        <template v-else>
          <div class="flex items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="text-[12px] font-semibold text-[var(--ink-primary)]">含封面编码器</div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                支持参考彩色封面统一色调（含 <code class="studio-code">ref-encoder-fp16.onnx</code>）
              </div>
            </div>
            <button
              type="button"
              role="switch"
              class="studio-switch"
              :class="{ on: reference }"
              :aria-checked="reference"
              :disabled="busy"
              aria-label="含封面编码器"
              @click="reference = !reference"
            ></button>
          </div>

          <p class="mt-2 border-t border-[var(--divider-light)] pt-2 text-[11px] leading-relaxed text-[var(--ink-muted)]">
            手动导入时，请将
            <code class="studio-code">colorizer-ref-fp16.onnx</code>、<code class="studio-code">null-tokens.bin</code>
            以及可选的
            <code class="studio-code">ref-encoder-fp16.onnx</code>
            放在同一目录后选择导入。
          </p>
        </template>
      </div>

      <!-- 操作栏 -->
      <template v-if="!(busy && activeScope === 'model')">
        <div
          v-if="confirmRemove"
          class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
        >
          <span class="font-medium text-[var(--accent-red)]">
            移除 ColorUNet 上色模型？（已导出的图片保留）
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
              @click="confirmRemove = false; runAction('model', 'remove')"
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
              :disabled="busy"
              @click="runAction('model', 'install', { reference })"
            >
              {{ status?.installed ? "校验并补齐" : reference ? "下载 122 MB" : "下载 66 MB" }}
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8] disabled:opacity-50"
              :disabled="busy"
              @click="runAction('model', 'import', { reference })"
            >
              导入目录
            </button>
            <button
              type="button"
              class="inline-flex cursor-pointer items-center gap-1 rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--accent-blue)] transition hover:bg-[#EFE8D8]"
              @click="openModelPage"
            >
              <span>PianoNic 模型页</span>
              <svg aria-hidden="true" width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                <path d="M2 10 10 2M3.5 2H10v6.5" />
              </svg>
            </button>
          </div>

          <button
            v-if="status?.installed"
            type="button"
            class="cursor-pointer rounded-[9px] border border-[#E5C8BE] bg-[#FAF0EC]/75 px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--accent-red)] transition hover:bg-[#FAF0EC] disabled:opacity-50"
            :disabled="busy"
            @click="confirmRemove = true"
          >
            移除模型
          </button>
        </div>
      </template>

      <details v-if="status?.history.length" class="studio-details mt-2.5">
        <summary class="flex cursor-pointer select-none items-center gap-1.5 text-[11.5px] font-semibold text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]">
          <svg class="studio-chevron shrink-0 transition-transform duration-150" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M9 18l6-6-6-6" />
          </svg>
          <span>最近导出的上色副本（{{ status.history.length }}）</span>
        </summary>
        <div class="mt-1.5 flex max-h-[96px] flex-col gap-1 overflow-y-auto rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-2.5 py-2 text-[11px] text-[var(--ink-secondary)]">
          <div
            v-for="item in status.history"
            :key="item"
            class="truncate"
            :title="item.startsWith('/') ? item : '系统相册 · ' + item"
          >
            {{ item.startsWith("/") ? item : "系统相册 · " + item }}
          </div>
        </div>
      </details>

      <p
        v-if="message && !busy && activeScope !== 'cache'"
        role="status"
        class="mt-2 rounded-[9px] border border-[var(--divider-light)] bg-[#F7F2E7] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-[var(--ink-secondary)] overflow-wrap-anywhere"
      >
        {{ message }}
      </p>
    </section>

    <!-- 高清与上色缓存 -->
    <section class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3">
      <div class="flex items-center justify-between gap-3">
        <div class="min-w-0">
          <div class="text-[13.5px] font-bold text-[var(--ink-primary)]">高清与上色缓存</div>
          <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            当前占用
            <strong class="serif-num font-bold text-[var(--accent-red)]">
              {{ formatBytes(status?.bytes ?? 0) }}
            </strong>
            · 超出上限或过期后自动清理
          </div>
        </div>
        <button
          type="button"
          class="shrink-0 cursor-pointer whitespace-nowrap rounded-[9px] border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:border-[#D9B8AE] hover:bg-[#FAF0EC] hover:text-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45"
          :disabled="busy"
          @click="runAction('cache', 'clear')"
        >
          清理缓存
        </button>
      </div>

      <div class="mt-2.5 flex flex-wrap items-center justify-between gap-x-3 gap-y-2 border-t border-[var(--divider-light)] pt-2.5">
        <div class="flex items-center gap-2">
          <span class="shrink-0 text-[11.5px] font-semibold text-[var(--ink-secondary)]">容量上限</span>
          <div
            class="inline-flex shrink-0 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5"
            role="radiogroup"
            aria-label="缓存容量"
          >
            <button
              v-for="opt in cacheSizeOptions"
              :key="opt.value"
              type="button"
              role="radio"
              :aria-checked="currentCacheMb === opt.value"
              class="cursor-pointer whitespace-nowrap rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition"
              :class="
                currentCacheMb === opt.value
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              @click="setCacheMb(opt.value)"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <span class="shrink-0 text-[11.5px] font-semibold text-[var(--ink-secondary)]">保留时长</span>
          <div
            class="inline-flex shrink-0 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5"
            role="radiogroup"
            aria-label="缓存天数"
          >
            <button
              v-for="opt in cacheDaysOptions"
              :key="opt.value"
              type="button"
              role="radio"
              :aria-checked="currentCacheDays === opt.value"
              class="cursor-pointer whitespace-nowrap rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition"
              :class="
                currentCacheDays === opt.value
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              @click="setCacheDays(opt.value)"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>
      </div>

      <p
        v-if="message && activeScope === 'cache'"
        role="status"
        class="mt-2 rounded-[9px] border border-[var(--divider-light)] bg-[#F7F2E7] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-[var(--ink-secondary)]"
      >
        {{ message }}
      </p>
    </section>
  </div>
</template>

<style scoped>
.studio-switch {
  width: 38px;
  height: 22px;
  border-radius: 999px;
  background: #D6CEBE;
  border: none;
  position: relative;
  cursor: pointer;
  transition: background-color 0.2s ease, opacity 0.2s ease;
  flex-shrink: 0;
}

.studio-switch::after {
  content: "";
  position: absolute;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: #FCF9F2;
  top: 3px;
  left: 3px;
  transition: transform 0.2s ease;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
}

.studio-switch.on {
  background: var(--accent-red);
}

.studio-switch.on::after {
  transform: translateX(16px);
}

.studio-switch:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.studio-code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 10.5px;
  padding: 1px 5px;
  border-radius: 5px;
  background: #EDE6D6;
  color: var(--ink-secondary);
  overflow-wrap: anywhere;
}

.studio-details summary {
  list-style: none;
}

.studio-details summary::-webkit-details-marker {
  display: none;
}

.studio-details[open] .studio-chevron {
  transform: rotate(90deg);
}
</style>
