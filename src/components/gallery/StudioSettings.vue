<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import ModelPackageCard from "@/components/common/ModelPackageCard.vue";
import { useStudio, type Action } from "@/api/studio";
import { useSettingsStore } from "@/stores/settings";
const props = withDefaults(defineProps<{ section?: "all" | "policy" | "paint" }>(), {
  section: "all"
});
const emit = defineEmits<{ changed: [] }>();
import { openExternalUrl } from "@/api/tauri";
import type { AppSettings } from "@/types/media";

const MODEL_PAGE_URL =
  "https://github.com/TangerineSpecter/KuroBox/releases/tag/colorunet-fp16-v1";

const originalPolicyOptions: Array<{
  value: AppSettings["originalPolicy"];
  label: string;
}> = [
  { value: "manual", label: "手动加载" },
  { value: "zoom", label: "放大时加载" },
  { value: "view", label: "查看大图时加载" },
  { value: "offline", label: "仅本地资源" }
];

const store = useSettingsStore();
const { refresh, status, message, run, busy, cancel } = useStudio(null);
const reference = ref(true);
const confirmRemove = ref(false);
const activeScope = ref<"model" | "cache" | null>(null);

const progressPercent = computed<number | null>(() => {
  const match = /(\d+)%$/.exec(message.value.trim());
  if (!match) return null;
  return Math.max(0, Math.min(100, Number(match[1])));
});

onMounted(() => {
  if (props.section !== "policy") {
    void refresh();
  }
});

async function runAction(
  scope: "model" | "cache",
  action: Action,
  args: Record<string, unknown> = {}
) {
  activeScope.value = scope;
  await run(action, args);
  emit("changed");
}

function setOriginalPolicy(value: AppSettings["originalPolicy"]) {
  if (store.settings.originalPolicy === value) return;
  void store.updateSettings({ originalPolicy: value });
}

function openModelPage() {
  void openExternalUrl(MODEL_PAGE_URL);
}
</script>

<template>
  <div class="flex flex-col gap-2.5">
    <!-- iCloud 原图加载（仅 macOS 支持） -->
    <section
      v-if="store.supportsCloudThumbnails && (props.section === 'all' || props.section === 'policy')"
      class="rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3"
    >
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

    <!-- 漫画自动上色 -->
    <ModelPackageCard
      v-if="props.section === 'all' || props.section === 'paint'"
      id="paint-settings"
      title="漫画自动上色"
      :badge="status?.installed ? (status.encoder ? '已安装 · 含参考封面' : '已安装基础包') : '未安装'"
      :badge-tone="status?.installed && status.encoder ? 'ok' : status?.installed ? 'neutral' : 'muted'"
      description="本地离线为黑白漫画自动上色，所有图片均在本机处理"
      :busy="busy && activeScope === 'model'"
      :busy-label="message || '正在处理…'"
      :percent="progressPercent"
      :confirm-remove="confirmRemove"
      confirm-text="移除漫画上色扩展包？（已导出的图片保留）"
      confirm-button-label="确认移除"
      @cancel="cancel"
      @cancel-remove="confirmRemove = false"
      @confirm-remove="confirmRemove = false; runAction('model', 'remove')"
    >
      <template #body>
        <div class="flex items-center justify-between gap-3">
          <div class="min-w-0">
            <div class="text-[12px] font-semibold text-[var(--ink-primary)]">支持参考彩色封面</div>
            <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
              开启后可选取彩色封面统一整套漫画色调；关闭后仅使用基础自动上色，下载包大小不变。
            </div>
          </div>
          <button
            type="button"
            role="switch"
            class="kuro-switch sm"
            :class="{ on: reference }"
            :aria-checked="reference"
            :disabled="busy"
            aria-label="支持参考彩色封面"
            @click="reference = !reference"
          ></button>
        </div>
      </template>
      <template #actions>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="cursor-pointer rounded-[9px] bg-[var(--card-dark)] px-3 py-1.5 text-[11.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90 disabled:opacity-50"
            :disabled="busy"
            @click="runAction('model', 'install', { reference })"
          >
            {{ status?.installed ? "校验并补齐" : "下载 113 MB" }}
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
            <span>下载离线包</span>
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
          移除扩展包
        </button>
      </template>
      <template #footer>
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
              :title="item.startsWith('/') || /^[A-Za-z]:[\\/]/.test(item) ? item : '系统相册 · ' + item"
            >
              {{ item.startsWith("/") || /^[A-Za-z]:[\\/]/.test(item) ? item : "系统相册 · " + item }}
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
      </template>
    </ModelPackageCard>

  </div>
</template>

<style scoped>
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
