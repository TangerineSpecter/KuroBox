<script setup lang="ts">
import { computed } from "vue";
import { isTauriRuntime } from "@/api/tauri";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const settingsStore = useSettingsStore();

const inTauri = isTauriRuntime();

const progressPercent = computed(() => {
  const { processed, total, isRunning } = library.scanProgress;
  if (!isRunning || total <= 0) return 0;
  return Math.min(100, Math.round((processed / total) * 100));
});
</script>

<template>
  <header
    data-tauri-drag-region
    class="relative z-10 flex h-[40px] shrink-0 items-center justify-between border-b border-[#DFD7C4] bg-[var(--titlebar-bg)] px-4 select-none"
    :class="inTauri && !settingsStore.isWindows ? 'pl-[82px]' : 'pl-4'"
  >
    <div class="flex items-center gap-2.5" data-tauri-drag-region>
      <div v-if="!inTauri" class="flex items-center gap-[7px]" aria-hidden="true">
        <span class="h-[11px] w-[11px] rounded-full bg-[#D86A5B]"></span>
        <span class="h-[11px] w-[11px] rounded-full bg-[#DFB55B]"></span>
        <span class="h-[11px] w-[11px] rounded-full bg-[#7EA468]"></span>
      </div>
      <span
        data-tauri-drag-region
        class="text-[12.5px] font-semibold tracking-[0.02em] text-[var(--ink-muted)]"
      >
        黑猫相册 · 照片库工作台
      </span>
    </div>

    <div class="flex items-center gap-2">
      <!-- 实时扫描进度条胶囊 -->
      <div
        v-if="library.scanProgress.isRunning"
        class="flex items-center gap-2 rounded-full border border-[#D9B8AE] bg-[#FAF1EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--accent-red)]"
      >
        <span class="inline-block h-2 w-2 animate-pulse rounded-full bg-[var(--accent-red)]"></span>
        <span>{{ library.scanProgress.stageLabel }}</span>
        <span v-if="library.scanProgress.total > 0" class="serif-num text-[11px]">
          <template v-if="library.scanProgress.stageLabel.startsWith('正在下载')">{{ formatBytes(library.scanProgress.processed) }} / {{ formatBytes(library.scanProgress.total) }}</template>
          <template v-else>{{ library.scanProgress.processed }}/{{ library.scanProgress.total }}</template>
          ({{ progressPercent }}%)
        </span>
        <button
          type="button"
          class="ml-1 cursor-pointer rounded px-1.5 py-0.5 text-[10.5px] text-[var(--ink-secondary)] hover:bg-black/5"
          @click="library.cancelActiveScan"
        >
          取消
        </button>
      </div>

      <!-- 累计已释放空间提示 -->
      <div
        v-if="library.overview.freedTotalBytes > 0"
        class="rounded-full border border-[#D8CEB8] bg-[#F7F1E2] px-2.5 py-1 text-[11px] font-semibold text-[#6B5120]"
      >
        累计已释放 {{ formatBytes(library.overview.freedTotalBytes) }}
      </div>

      <!-- 数据源导入快捷按钮 -->
      <button
        type="button"
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--card-border)] bg-[var(--card-light)] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#FFFDF8]"
        @click="settingsStore.openScanSourceModal"
      >
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M12 5v14M5 12h14" />
        </svg>
        <span>导入照片源</span>
      </button>

      <!-- 图库同步状态胶囊 -->
      <button
        type="button"
        class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[rgba(252,249,242,0.82)] px-2.5 py-1 text-[11.5px] text-[var(--ink-secondary)] transition hover:bg-[#FFFDF8]"
        @click="
          library.overview.totalCount === 0
            ? settingsStore.openScanSourceModal()
            : library.setActiveView('albums')
        "
      >
        <span v-if="library.isDemoMode">演示图库 · {{ library.overview.totalCount }} 项媒体</span>
        <span v-else-if="library.overview.totalCount === 0">未导入照片源 · 点击开始</span>
        <span v-else>已同步 · {{ library.overview.totalCount }} 项媒体</span>
      </button>
    </div>
  </header>
</template>
