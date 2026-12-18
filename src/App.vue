<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { isTauriRuntime } from "@/api/tauri";
import UpdateToast from "@/components/common/UpdateToast.vue";
import { useUpdaterStore } from "@/stores/updater";
import DesktopSidebar from "@/components/layout/DesktopSidebar.vue";
import DesktopTitlebar from "@/components/layout/DesktopTitlebar.vue";
import CleanupModal from "@/components/modals/CleanupModal.vue";
import PhotoLightboxModal from "@/components/modals/PhotoLightboxModal.vue";
import ScanSourceModal from "@/components/modals/ScanSourceModal.vue";
import SettingsModal from "@/components/modals/SettingsModal.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
import { formatBytes } from "@/utils/format";
import AlbumsView from "@/views/AlbumsView.vue";
import AnalyticsView from "@/views/AnalyticsView.vue";
import SemanticGraphView from "@/views/SemanticGraphView.vue";
import SmartCleanView from "@/views/SmartCleanView.vue";
import SwipeView from "@/views/SwipeView.vue";
import WorkspaceView from "@/views/WorkspaceView.vue";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();

const updates = useUpdaterStore();
const refreshing = ref(false);

const headerMeta = computed(() => {
  const ov = library.overview;
  switch (library.activeView) {
    case "analytics":
      return {
        title: "照片库分析",
        sub:
          ov.totalCount > 0
            ? `跨越 ${ov.insights.spanYears} 年 ${ov.insights.spanMonths} 个月 · 累计 ${ov.totalCount} 项记录`
            : "导入照片后自动生成空间分布与拍摄洞察"
      };
    case "smartclean":
      return {
        title: "智能去重与废片审查",
        sub: `发现 ${ov.similarGroupsCount} 组重复/相似候选 · ${ov.utilityCount} 项低价值废片待复核`
      };
    case "albums":
      return {
        title: "我的相册",
        sub: "点击任意智能分类或挂载的本地目录可直接整理"
      };
    case "swipe":
      return {
        title: "划一划",
        sub: ""
      };
    case "graph": {
      const vecCount = library.isDemoMode
        ? library.galleryAssets.filter((a) => a.mediaType === "image").length
        : settingsStore.semantic.count;
      return {
        title: "照片星图",
        sub:
          vecCount > 0
            ? `已收录 ${vecCount.toLocaleString()} 张照片，按画面内容串联主题与相似回忆`
            : "按画面内容自动串联相似照片与拍摄主题"
      };
    }
    default:
      return {
        title: "整理工作台",
        sub:
          ov.totalCount > 0
            ? `照片与视频共占用 ${formatBytes(ov.totalBytes)} · 视频占比 ${library.videoPercent.toFixed(0)}%（${formatBytes(ov.videosBytes)}）`
            : "欢迎使用黑猫相册 · 请选择本地照片目录或连接系统“照片”图库"
      };
  }
});

async function handleRefresh() {
  refreshing.value = true;
  if (isTauriRuntime()) {
    await library.rescanAllSources();
  } else {
    await library.refreshFromBackend(false);
    await cleanup.refreshSwipeDeck();
  }
  setTimeout(() => {
    refreshing.value = false;
  }, 600);
}

function handleGlobalKeyDown(e: KeyboardEvent) {
  if (e.defaultPrevented || cleanup.savingReview || e.key !== "Escape" || e.isComposing) return;
  if (lightbox.isOpen) {
    e.preventDefault();
    lightbox.close();
  } else if (settingsStore.scanSourceModalOpen) {
    e.preventDefault();
    settingsStore.closeScanSourceModal();
  } else if (settingsStore.settingsModalOpen) {
    e.preventDefault();
    settingsStore.closeSettings();
  } else if (cleanup.modalOpen) {
    e.preventDefault();
    cleanup.closeModal();
  }
}

onMounted(async () => {
  window.addEventListener("keydown", handleGlobalKeyDown);
  updates.start();
  await settingsStore.initSettings();
  await library.initLibrary();
  await cleanup.refreshSwipeDeck();
});

onBeforeUnmount(() => {
  updates.stop();
  window.removeEventListener("keydown", handleGlobalKeyDown);
});
</script>

<template>
  <div :inert="cleanup.modalOpen" class="kuro-paper-grain flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg-paper)]">
    <DesktopTitlebar />

    <div class="relative z-10 flex min-h-0 flex-1">
      <DesktopSidebar />

      <main
        class="flex min-w-0 flex-1 flex-col"
        :class="
          library.activeView === 'graph'
            ? 'overflow-hidden gap-2.5 px-5 pt-3.5 pb-4'
            : library.activeView === 'swipe'
              ? 'overflow-y-auto gap-2 px-4 py-3'
              : 'overflow-y-auto gap-3.5 px-6 pt-4 pb-5'
        "
      >
        <header class="flex items-center justify-between gap-3">
          <div>
            <h1 class="text-[22px] leading-[1.2] font-extrabold text-[var(--ink-primary)]">
              {{ headerMeta.title }}
            </h1>
            <p v-if="headerMeta.sub" class="mt-0.5 text-[12.5px] text-[var(--ink-muted)]">
              {{ headerMeta.sub }}
            </p>
          </div>

          <div class="flex items-center gap-2.5">
            <button
              type="button"
              class="circle-btn"
              :class="{ spinning: refreshing || library.scanProgress.isRunning }"
              aria-label="增量重扫照片库"
              title="增量重扫全部已导入照片源"
              @click="handleRefresh"
            >
              <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                <path d="M21 4v5h-5" />
              </svg>
            </button>

            <button
              type="button"
              class="inline-flex cursor-pointer items-center gap-1.5 rounded-[12px] bg-[var(--accent-red)] px-3.5 py-2 text-[13px] font-bold text-[#FAF6EE] shadow-[0_3px_10px_rgba(169,81,64,0.24)] transition hover:-translate-y-[1px] hover:bg-[var(--accent-red-dark)]"
              @click="cleanup.openCategoryModal('random')"
            >
              <span>随机整理 10 项</span>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
                <path d="M9 6l6 6-6 6" />
              </svg>
            </button>
          </div>
        </header>

        <WorkspaceView v-if="library.activeView === 'workspace'" />
        <AnalyticsView v-else-if="library.activeView === 'analytics'" />
        <SmartCleanView v-else-if="library.activeView === 'smartclean'" />
        <AlbumsView v-else-if="library.activeView === 'albums'" />
        <SwipeView v-else-if="library.activeView === 'swipe'" />
        <SemanticGraphView v-else-if="library.activeView === 'graph'" />
      </main>
    </div>

    <UpdateToast v-if="updates.release" :key="updates.release.version" />
    <CleanupModal />
    <SettingsModal />
    <ScanSourceModal />
    <PhotoLightboxModal />

    <!-- 全局轻量 Toast -->
    <Transition
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="opacity-0 translate-y-4"
      enter-to-class="opacity-100 translate-y-0"
      leave-active-class="transition duration-150 ease-in"
      leave-from-class="opacity-100 translate-y-0"
      leave-to-class="opacity-0 translate-y-4"
    >
      <div
        v-if="library.toastVisible"
        role="status"
        aria-live="polite"
        :class="cleanup.modalOpen ? 'top-16' : 'bottom-6'"
        class="pointer-events-none fixed left-1/2 z-[100] -translate-x-1/2 whitespace-nowrap rounded-full bg-[var(--card-dark)] px-4.5 py-2.5 text-[13px] font-semibold text-[var(--ink-on-dark)] shadow-[0_10px_26px_rgba(24,22,18,0.28)]"
      >
        {{ library.toastMessage }}
      </div>
    </Transition>
  </div>
</template>
