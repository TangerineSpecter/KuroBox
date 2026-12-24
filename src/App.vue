<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { isTauriRuntime } from "@/api/tauri";
import UpdateToast from "@/components/common/UpdateToast.vue";
import { useUpdaterStore } from "@/stores/updater";
import DesktopSidebar from "@/components/layout/DesktopSidebar.vue";
import DesktopTitlebar from "@/components/layout/DesktopTitlebar.vue";
import PageHeader from "@/components/layout/PageHeader.vue";
import CleanupModal from "@/components/modals/CleanupModal.vue";
import PhotoLightboxModal from "@/components/modals/PhotoLightboxModal.vue";
import ScanSourceModal from "@/components/modals/ScanSourceModal.vue";
import SettingsModal from "@/components/modals/SettingsModal.vue";
import SearchResultsView from "@/components/search/SearchResultsView.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSearchStore } from "@/stores/search";
import { useSettingsStore } from "@/stores/settings";
import { formatBytes } from "@/utils/format";
import AlbumsView from "@/views/AlbumsView.vue";
import AnalyticsView from "@/views/AnalyticsView.vue";
import CullingView from "@/views/CullingView.vue";
import FoldersView from "@/views/FoldersView.vue";
import PeopleView from "@/views/PeopleView.vue";
import SemanticGraphView from "@/views/SemanticGraphView.vue";
import SmartCleanView from "@/views/SmartCleanView.vue";
import SwipeView from "@/views/SwipeView.vue";
import WorkspaceView from "@/views/WorkspaceView.vue";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();
const lightbox = useLightboxStore();
const search = useSearchStore();

watch(
  () => library.activeView,
  () => {
    if (search.active) search.closeSearch();
  }
);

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
    case "culling":
      return {
        title: "摄影选片",
        sub: `当前范围：${library.cullingScope.displayName} · RAW 内嵌预览直出 · 分主题 1~5 星自动评级与 XMP 互通`
      };
    case "folders":
      return {
        title: "文件夹目录",
        sub: "按日期或活动子目录独立选片、评星与废片清理，告别全库混在一起"
      };
    case "people":
      return {
        title: "人物管理",
        sub: "人像高星精选、闭眼排查与人物分组管理"
      };
    default:
      return {
        title: "整理工作台",
        sub:
          ov.totalCount > 0
            ? `照片与视频共占用 ${formatBytes(ov.totalBytes)} · 视频占比 ${library.videoPercent.toFixed(0)}%（${formatBytes(ov.videosBytes)}）`
            : settingsStore.supportsSystemPhotos
              ? "欢迎使用黑猫相册 · 请选择本地照片目录或连接系统“照片”图库"
              : "欢迎使用黑猫相册 · 请先选择本地照片目录"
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
  } else if (search.active) {
    e.preventDefault();
    search.closeSearch();
  }
}

onMounted(async () => {
  window.addEventListener("keydown", handleGlobalKeyDown);
  updates.start();
  await settingsStore.initSettings();
  await library.initLibrary();
  await cleanup.refreshSwipeDeck();
  void search.refreshStatuses();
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
        class="flex min-h-0 min-w-0 flex-1 flex-col"
        :class="
          search.active
            ? 'overflow-y-auto gap-3.5 px-6 pt-4 pb-5'
            : library.activeView === 'graph' || library.activeView === 'culling'
              ? 'overflow-hidden gap-2.5 px-5 pt-3 pb-3'
              : library.activeView === 'smartclean'
                ? 'overflow-hidden'
                : library.activeView === 'swipe'
                  ? 'overflow-y-auto gap-2 px-4 py-3'
                  : 'overflow-y-auto gap-3.5 px-6 pt-4 pb-5'
        "
      >
        <PageHeader
          v-if="search.active || library.activeView !== 'smartclean'"
          :title="search.active ? '搜图结果' : headerMeta.title"
          :sub="search.active ? '本地图内文字 (OCR) 与自然语言画面混合检索' : headerMeta.sub"
          :spinning="refreshing || library.scanProgress.isRunning"
          @refresh="handleRefresh"
          @random-clean="cleanup.openCategoryModal('random')"
        />

        <SearchResultsView v-if="search.active" />
        <WorkspaceView v-else-if="library.activeView === 'workspace'" />
        <AnalyticsView v-else-if="library.activeView === 'analytics'" />
        <SmartCleanView v-else-if="library.activeView === 'smartclean'">
          <template #header>
            <PageHeader
              :title="headerMeta.title"
              :sub="headerMeta.sub"
              :spinning="refreshing || library.scanProgress.isRunning"
              @refresh="handleRefresh"
              @random-clean="cleanup.openCategoryModal('random')"
            />
          </template>
        </SmartCleanView>
        <AlbumsView v-else-if="library.activeView === 'albums'" />
        <SwipeView v-else-if="library.activeView === 'swipe'" />
        <SemanticGraphView v-else-if="library.activeView === 'graph'" />
        <CullingView v-else-if="library.activeView === 'culling'" />
        <FoldersView v-else-if="library.activeView === 'folders'" />
        <PeopleView v-else-if="library.activeView === 'people'" />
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
