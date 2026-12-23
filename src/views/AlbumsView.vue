<script setup lang="ts">
import { ref } from "vue";
import DeleteAlbumDialog from "@/components/modals/DeleteAlbumDialog.vue";
import AlbumCover from "@/components/gallery/AlbumCover.vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { CategoryKey, PhotoKitAlbumDto, ScanSourceDto } from "@/types/media";
import { formatBytes, formatDateTime } from "@/utils/format";

const deleteDialog = ref<InstanceType<typeof DeleteAlbumDialog>>();
const library = useLibraryStore();
const cleanup = useCleanupStore();
const settingsStore = useSettingsStore();

function openAlbum(category: CategoryKey) {
  cleanup.openCategoryModal(category);
}

function openSourceAssets(src: ScanSourceDto) {
  cleanup.openCategoryModal("all", {
    sourceRoot: src.pathOrId,
    title: src.displayName,
    subtitle: `${src.pathOrId} · 共 ${src.assetCount} 项媒体`
  });
}

function openPhotoKitAlbum(alb: PhotoKitAlbumDto) {
  cleanup.openCategoryModal("all", {
    albumLocalId: alb.localId,
    title: alb.title,
    subtitle: `macOS 系统相册 · 共 ${alb.assetCount} 项媒体`
  });
}
</script>

<template>
  <div class="flex flex-col gap-5">
    <div class="grid grid-cols-3 gap-3.5">
      <button type="button" class="album-tile" @click="openAlbum('all')">
        <AlbumCover
          category="all"
          :count="library.overview.totalCount"
          style="background: linear-gradient(135deg, #2D2A24, #4D473C)"
        >
          <svg width="36" height="36" viewBox="0 0 38 38" fill="none">
            <rect x="6" y="8" width="26" height="22" rx="4" fill="#EFE6D0" />
            <circle cx="14" cy="16" r="3" fill="#C4533C" />
            <path d="M8 27 L16 19 L22 24 L26 20 L31 27 Z" fill="#D6B86C" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">最近项目</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.totalCount }} 项 · {{ formatBytes(library.overview.totalBytes) }}
        </div>
      </button>

      <button type="button" class="album-tile" @click="openAlbum('screenshots')">
        <AlbumCover
          category="screenshots"
          :count="library.overview.screenshotsCount"
          style="background: linear-gradient(135deg, #E5D4A8, #D6B86C)"
        >
          <svg width="34" height="34" viewBox="0 0 34 34" fill="none">
            <path d="M11 6 V22 H28" stroke="#1E1D19" stroke-width="2.5" stroke-linecap="round" />
            <path d="M6 11 H23 V28" stroke="#1E1D19" stroke-width="2.5" stroke-linecap="round" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">系统截图</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.screenshotsCount }} 项 ·
          {{ formatBytes(library.overview.screenshotsBytes) }}
        </div>
      </button>

      <button type="button" class="album-tile" @click="openAlbum('videos')">
        <AlbumCover
          category="videos"
          :count="library.overview.videosCount"
          style="background: linear-gradient(135deg, #B65A48, #8E3F30)"
        >
          <svg width="34" height="34" viewBox="0 0 34 34" fill="none">
            <rect x="5" y="7" width="24" height="20" rx="4" fill="#FAF5E8" />
            <path d="M14 12.5 L22 17 L14 21.5 Z" fill="#A95140" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">视频合集</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.videosCount }} 项 · {{ formatBytes(library.overview.videosBytes) }}
        </div>
      </button>

      <button v-if="settingsStore.supportsLivePhotoSlim" type="button" class="album-tile" @click="openAlbum('livephotos')">
        <AlbumCover
          category="livephotos"
          :count="library.overview.livePhotosCount"
          style="background: linear-gradient(135deg, #4B6E8D, #2D465C)"
        >
          <svg width="34" height="34" viewBox="0 0 34 34" fill="none">
            <circle cx="17" cy="17" r="10" stroke="#FAF5E8" stroke-width="2" stroke-dasharray="3 2.5" />
            <circle cx="17" cy="17" r="4.5" fill="#E0BC64" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">Live Photos</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.livePhotosCount }} 项 ·
          {{ formatBytes(library.overview.livePhotosBytes) }}
        </div>
      </button>

      <button type="button" class="album-tile" @click="openAlbum('onthisday')">
        <AlbumCover
          category="onthisday"
          :count="library.overview.onThisDayCount"
          style="background: linear-gradient(135deg, #DED3BE, #CBBCA0)"
        >
          <svg width="34" height="34" viewBox="0 0 34 34" fill="none">
            <circle cx="17" cy="18" r="9" fill="#1E1D19" />
            <path d="M11 13 L11 7 L16 11 Z M23 13 L23 7 L18 11 Z" fill="#1E1D19" />
            <circle cx="14" cy="17.5" r="2.1" fill="#C4EC27" />
            <circle cx="20" cy="17.5" r="2.1" fill="#C4EC27" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">往年今日回忆</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.onThisDayCount }} 项 · 历年同日拍摄
        </div>
      </button>

      <button type="button" class="album-tile" @click="library.setActiveView('smartclean')">
        <AlbumCover
          category="duplicates"
          :count="library.overview.duplicatesCount"
          style="background: linear-gradient(135deg, #47423B, #25231E)"
        >
          <svg width="34" height="34" viewBox="0 0 34 34" fill="none">
            <rect x="13" y="9" width="13" height="16" rx="2.5" fill="#C4533C" />
            <rect x="8" y="7" width="13" height="16" rx="2.5" fill="#FAF5E8" />
          </svg>
        </AlbumCover>
        <div class="text-[14px] font-bold text-[var(--ink-primary)]">待清理重复</div>
        <div class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
          {{ library.overview.duplicatesCount }} 项 ·
          {{ formatBytes(library.overview.duplicatesBytes) }}
        </div>
      </button>
    </div>

    <!-- 本地已导入文件夹与系统图库 -->
    <section class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="mb-3 flex items-center justify-between">
        <div>
          <h3 class="text-[15px] font-extrabold text-[var(--ink-primary)]">
            {{ settingsStore.supportsSystemPhotos ? "已挂载本地目录与系统图库" : "已添加本地照片目录" }}
          </h3>
          <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            {{ settingsStore.supportsSystemPhotos ? "点击任意卡片可直接浏览该目录内的真实照片；遵循 macOS 细粒度授权规范" : "点击任意卡片可直接浏览该目录内的真实照片，支持随时增量扫描或移除" }}
          </p>
        </div>
        <button
          type="button"
          class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-on-dark)] hover:bg-[var(--accent-red)]"
          @click="settingsStore.openScanSourceModal"
        >
          + 添加照片源
        </button>
      </div>

      <div
        v-if="library.scanSources.length === 0"
        class="rounded-[14px] border border-dashed border-[var(--card-border)] bg-[#FAF6EC] py-6 text-center text-[12.5px] text-[var(--ink-muted)]"
      >
        {{ settingsStore.supportsSystemPhotos ? "尚未导入本地文件夹或连接系统相册，点击右上角「+ 添加照片源」即可开始扫描" : "尚未添加本地照片目录，点击右上角「+ 添加照片源」即可开始扫描" }}
      </div>

      <div v-else class="grid grid-cols-2 gap-2.5">
        <div
          v-for="src in library.scanSources"
          :key="src.id"
          role="button"
          tabindex="0"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-[14px] border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-2.5 transition hover:border-[#C8B99D] hover:bg-[#F3ECDC]"
          @click="openSourceAssets(src)"
          @keydown.enter="openSourceAssets(src)"
        >
          <div class="min-w-0">
            <div class="truncate text-[13px] font-bold text-[var(--ink-primary)]">
              {{ src.displayName }}
            </div>
            <div class="truncate text-[11px] text-[var(--ink-muted)]">
              {{ src.assetCount }} 项 ·
              {{ src.lastScannedAt ? formatDateTime(src.lastScannedAt) : src.pathOrId }}
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
              @click.stop="
                src.sourceType === 'photokit'
                  ? library.startPhotoKitLibraryScan()
                  : library.startLocalFolderScan(src.pathOrId)
              "
            >
              增量扫描
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-red)] hover:bg-[#F5E0D9]"
              @click.stop="library.removeScanSource(src.id)"
            >
              移除
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- 已授权系统相册子集（仅 macOS） -->
    <section
      v-if="settingsStore.supportsSystemPhotos && library.photoKitAlbums.length > 0"
      class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4"
    >
      <div class="mb-3 flex items-center justify-between">
        <div>
          <h3 class="text-[15px] font-extrabold text-[var(--ink-primary)]">macOS 系统自建相册</h3>
          <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            通过 PhotoKit 实时读取的系统相册列表
          </p>
        </div>
        <span class="text-[11.5px] text-[var(--ink-muted)]">
          共 {{ library.photoKitAlbums.length }} 个相册
        </span>
      </div>
      <div class="grid grid-cols-3 gap-2.5">
        <div
          v-for="alb in library.photoKitAlbums"
          :key="alb.localId"
          class="flex min-w-0 items-center rounded-[12px] border border-[var(--card-border)] bg-[#FAF6EC] transition hover:bg-[#F3ECDC]"
        >
          <button
            type="button"
            :title="alb.title"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 p-2 text-left"
            @click="openPhotoKitAlbum(alb)"
          >
            <AlbumCover :cover-urls="alb.coverUrls" :count="alb.assetCount">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
                <rect x="3" y="4" width="18" height="16" rx="3" />
                <circle cx="9" cy="10" r="1.5" />
                <path d="m4 18 5-5 3 3 4-5 5 6" />
              </svg>
            </AlbumCover>
            <div class="min-w-0">
              <div class="truncate text-[13px] font-bold text-[var(--ink-primary)]">
                {{ alb.title }}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">{{ alb.assetCount }} 项</div>
            </div>
          </button>
          <button
            v-if="alb.canDelete"
            type="button"
            :aria-label="'删除相册「' + alb.title + '」'"
            title="删除相册"
            class="mr-1 cursor-pointer rounded-lg p-2 text-[var(--ink-muted)] hover:bg-[#FAF0EC] hover:text-[var(--accent-red)]"
            @click="deleteDialog?.open(alb)"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
              <path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7" />
            </svg>
          </button>
        </div>
      </div>
    </section>
    <DeleteAlbumDialog ref="deleteDialog" />
  </div>
</template>

<style scoped>
.album-tile {
  background: var(--card-light);
  border: 1px solid var(--card-border);
  border-radius: 18px;
  padding: 12px;
  text-align: left;
  cursor: pointer;
  transition: transform 0.16s ease, box-shadow 0.16s ease;
}

.album-tile:hover {
  transform: translateY(-1px);
  box-shadow: 0 6px 14px rgba(45, 38, 26, 0.07);
}
</style>
