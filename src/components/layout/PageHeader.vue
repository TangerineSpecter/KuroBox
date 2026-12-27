<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLightboxStore } from "@/stores/lightbox";
import { useSearchStore } from "@/stores/search";
import { useSettingsStore } from "@/stores/settings";
import { formatShortcutForDisplay, matchesShortcut } from "@/utils/shortcut";

defineProps<{
  title: string;
  sub?: string;
  spinning?: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  randomClean: [];
}>();

const search = useSearchStore();
const lightbox = useLightboxStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const searchShortcutLabel = computed(() =>
  formatShortcutForDisplay(settingsStore.settings.searchShortcut)
);
const inputRef = ref<HTMLInputElement | null>(null);
const focused = ref(false);
const localInput = ref(search.query);

watch(
  () => search.query,
  (val) => {
    if (val !== localInput.value) {
      localInput.value = val;
    }
  }
);

watch(
  () => search.focusToken,
  () => {
    inputRef.value?.focus();
    inputRef.value?.select();
  }
);

function submitSearch() {
  const q = localInput.value.trim();
  if (!q) {
    search.closeSearch();
    return;
  }
  focused.value = false;
  void search.executeSearch(q);
}

function clearSearch() {
  localInput.value = "";
  search.query = "";
  search.closeSearch();
  inputRef.value?.focus();
}

function pickSuggestion(q: string) {
  localInput.value = q;
  focused.value = false;
  void search.executeSearch(q);
}

function onBlur() {
  setTimeout(() => {
    focused.value = false;
  }, 150);
}

function onInputEsc(e: KeyboardEvent) {
  if (e.isComposing) return;
  e.stopPropagation();
  if (search.active) {
    clearSearch();
  } else {
    inputRef.value?.blur();
  }
}

function onShortcutKey(e: KeyboardEvent) {
  if (
    e.defaultPrevented ||
    e.isComposing ||
    lightbox.isOpen ||
    cleanup.modalOpen ||
    settingsStore.settingsModalOpen ||
    settingsStore.scanSourceModalOpen ||
    Boolean(document.querySelector('dialog[open], [data-modal-open="true"]'))
  ) {
    return;
  }
  if (matchesShortcut(e, settingsStore.settings.searchShortcut)) {
    e.preventDefault();
    inputRef.value?.focus();
    inputRef.value?.select();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onShortcutKey);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onShortcutKey);
});

const quickSuggestions = [
  "截图 发票",
  "取件码",
  "2025年 海边日落",
  "草坪上的猫"
];
</script>

<template>
  <header class="flex shrink-0 items-center justify-between gap-3">
    <div class="min-w-0 shrink-0">
      <h1 class="text-[22px] leading-[1.2] font-extrabold text-[var(--ink-primary)]">
        {{ title }}
      </h1>
      <p v-if="sub" class="mt-0.5 text-[12.5px] text-[var(--ink-muted)]">
        {{ sub }}
      </p>
    </div>

    <!-- 中右胶囊全局搜图入口（支持 OCR 文字 + 自然语言画面混合检索） -->
    <div class="relative mx-2 min-w-[200px] max-w-[380px] flex-1">
      <form
        class="flex h-[38px] items-center gap-2 rounded-full border bg-[var(--card-light)] px-3.5 shadow-[0_2px_8px_rgba(32,26,18,0.05)] transition"
        :class="
          focused || search.active
            ? 'border-[var(--accent-red)] ring-2 ring-[rgba(169,81,64,0.14)]'
            : 'border-[var(--card-border)] hover:border-[#C9BEA8]'
        "
        @submit.prevent="submitSearch"
      >
        <svg
          class="shrink-0 text-[var(--ink-muted)]"
          width="15"
          height="15"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2.2"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <circle cx="11" cy="11" r="7" />
          <path d="M20 20l-3.5-3.5" />
        </svg>

        <input
          ref="inputRef"
          v-model="localInput"
          type="text"
          class="min-w-0 flex-1 bg-transparent text-[13px] font-medium text-[var(--ink-primary)] placeholder:text-[var(--ink-muted)] focus:outline-none"
          placeholder="搜图内文字或画面内容…"
          aria-label="搜图内文字或画面内容"
          @focus="focused = true"
          @blur="onBlur"
          @keydown.esc="onInputEsc"
        />

        <button
          v-if="localInput"
          type="button"
          class="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full bg-[#ECE5D7] text-[var(--ink-secondary)] transition hover:bg-[#DFD5C2]"
          aria-label="清空搜索"
          @mousedown.prevent="clearSearch"
        >
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round">
            <path d="M18 6L6 18M6 6l12 12" />
          </svg>
        </button>

        <kbd
          v-else-if="searchShortcutLabel"
          class="hidden shrink-0 rounded-[6px] border border-[var(--divider-light)] bg-[#F5F0E4] px-1.5 py-0.5 font-sans text-[10.5px] font-semibold text-[var(--ink-muted)] sm:inline-block"
        >
          {{ searchShortcutLabel }}
        </kbd>
      </form>

      <!-- 聚焦时的轻量搜索建议浮层 -->
      <div
        v-if="focused && !localInput"
        class="absolute top-[44px] right-0 left-0 z-40 rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] p-3 shadow-[0_14px_32px_rgba(24,22,18,0.16)]"
      >
        <div v-if="search.history.length > 0" class="mb-2.5">
          <div class="mb-1.5 flex items-center justify-between text-[11px] font-semibold text-[var(--ink-muted)]">
            <span>最近搜索</span>
            <button
              type="button"
              class="cursor-pointer text-[var(--ink-muted)] hover:text-[var(--accent-red)]"
              @mousedown.prevent="search.clearHistory()"
            >
              清空
            </button>
          </div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="item in search.history"
              :key="item"
              type="button"
              class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-2.5 py-1 text-[11.5px] font-medium text-[var(--ink-primary)] transition hover:border-[var(--accent-red)] hover:bg-[#FAF0EC]"
              @mousedown.prevent="pickSuggestion(item)"
            >
              {{ item }}
            </button>
          </div>
        </div>

        <div>
          <div class="mb-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">试试这样搜</div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="tip in quickSuggestions"
              :key="tip"
              type="button"
              class="cursor-pointer rounded-full border border-[var(--divider-light)] bg-[#F5EFE2] px-2.5 py-1 text-[11.5px] font-medium text-[var(--ink-secondary)] transition hover:border-[var(--accent-gold-bar)] hover:text-[var(--ink-primary)]"
              @mousedown.prevent="pickSuggestion(tip)"
            >
              {{ tip }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-2.5">
      <button
        type="button"
        class="circle-btn"
        :class="{ spinning }"
        aria-label="增量重扫照片库"
        title="增量重扫全部已导入照片源"
        @click="emit('refresh')"
      >
        <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M21 12a9 9 0 1 1-2.64-6.36" />
          <path d="M21 4v5h-5" />
        </svg>
      </button>

      <button
        type="button"
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-[12px] bg-[var(--accent-red)] px-3.5 py-2 text-[13px] font-bold text-[#FAF6EE] shadow-[0_3px_10px_rgba(169,81,64,0.24)] transition hover:-translate-y-[1px] hover:bg-[var(--accent-red-dark)]"
        @click="emit('randomClean')"
      >
        <span>随机整理 10 项</span>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M9 6l6 6-6 6" />
        </svg>
      </button>
    </div>
  </header>
</template>
