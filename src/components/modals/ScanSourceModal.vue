<script setup lang="ts">
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";

const library = useLibraryStore();
const settingsStore = useSettingsStore();

async function handlePickFolder() {
  const ok = await library.pickAndScanLocalDirectory();
  if (ok) {
    settingsStore.closeScanSourceModal();
  }
}

async function handlePhotoKitScan() {
  const ok = await library.startPhotoKitLibraryScan();
  if (ok) {
    settingsStore.closeScanSourceModal();
  }
}

async function handleRescanSource(path: string, type: "local" | "photokit") {
  settingsStore.closeScanSourceModal();
  if (type === "photokit") {
    await library.startPhotoKitLibraryScan();
  } else {
    await library.startLocalFolderScan(path);
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="settingsStore.scanSourceModalOpen"
      class="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(24,22,18,0.48)] p-4 backdrop-blur-[3px]"
      role="dialog"
      aria-modal="true"
      @click.self="settingsStore.closeScanSourceModal"
    >
      <div
        class="flex max-h-[84vh] w-full max-w-[520px] flex-col overflow-hidden rounded-[24px] border border-[var(--card-border)] bg-[var(--bg-paper)] shadow-[0_22px_48px_rgba(20,18,14,0.28)]"
      >
        <div
          class="flex items-center justify-between border-b border-[var(--divider-light)] bg-[var(--card-light)] px-5 py-4"
        >
          <div>
            <div class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">
              导入照片数据源
            </div>
            <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
              {{ settingsStore.supportsSystemPhotos ? "本机分析，按需获取预览图，支持 HEIC / RAW / 视频与 iCloud 零原图下载分析" : "本机离线分析，支持直接添加本地目录 / 移动硬盘 / NAS，自动生成预览图并跳过云端占位符" }}
            </div>
          </div>
          <button
            type="button"
            class="circle-btn"
            style="width: 32px; height: 32px"
            aria-label="关闭"
            @click="settingsStore.closeScanSourceModal"
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round">
              <path d="M18 6L6 18M6 6l12 12" />
            </svg>
          </button>
        </div>

        <div class="flex flex-1 flex-col gap-3 overflow-y-auto p-5">
          <!-- 本地文件夹 / 移动硬盘 -->
          <button
            type="button"
            class="flex cursor-pointer items-center justify-between gap-4 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4 text-left transition hover:border-[#C8B99D] hover:shadow-[0_6px_16px_rgba(45,38,26,0.07)]"
            @click="handlePickFolder"
          >
            <div>
              <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">
                选择本地文件夹 / 移动硬盘 / NAS
              </div>
              <div class="mt-1 text-[12px] text-[var(--ink-muted)]">
                {{ settingsStore.isWindows ? "Rust 多线程遍历 + EXIF/Shell 硬件缩略图 + BLAKE3 / dHash 去重" : "Rust 多线程遍历 + ImageIO/AVFoundation 缩略图 + BLAKE3 / dHash 去重" }}
              </div>
            </div>
            <span
              class="shrink-0 rounded-full bg-[var(--card-dark)] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-on-dark)]"
            >
              选择目录
            </span>
          </button>

          <!-- 系统“照片”图库（PhotoKit，仅 macOS） -->
          <button
            v-if="settingsStore.supportsSystemPhotos"
            type="button"
            class="flex cursor-pointer items-center justify-between gap-4 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4 text-left transition hover:border-[#C8B99D] hover:shadow-[0_6px_16px_rgba(45,38,26,0.07)]"
            @click="handlePhotoKitScan"
          >
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[15px] font-extrabold text-[var(--ink-primary)]">
                  连接 macOS 系统“照片”图库
                </span>
                <span class="rounded-full bg-[#EEF3F7] px-2 py-0.5 text-[10.5px] font-bold text-[var(--accent-blue)]">
                  iCloud 零原图下载
                </span>
              </div>
              <div class="mt-1 text-[12px] text-[var(--ink-muted)]">
                自动请求相册授权，扫描仅使用缩略图与体积索引，不主动加载原图
              </div>
            </div>
            <span
              class="shrink-0 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-primary)]"
            >
              连接相册
            </span>
          </button>

          <!-- 已授权历史目录 -->
          <div v-if="library.scanSources.length > 0" class="mt-1">
            <div class="mb-2 text-[12px] font-bold text-[var(--ink-muted)]">已索引数据源</div>
            <div class="flex flex-col gap-2">
              <div
                v-for="src in library.scanSources"
                :key="src.id"
                class="flex items-center justify-between gap-2 rounded-[13px] border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="truncate text-[13px] font-bold text-[var(--ink-primary)]">
                    {{ src.displayName }}
                  </div>
                  <div class="truncate text-[11px] text-[var(--ink-muted)]">
                    {{ src.pathOrId }} · {{ src.assetCount }} 项
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    class="cursor-pointer rounded-full border px-2.5 py-1 text-[11px] font-bold transition"
                    :class="
                      (src.sourceRole ?? 'daily') === 'studio'
                        ? 'border-[#C9A45C] bg-[#FDF6E3] text-[#8E691E]'
                        : 'border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-secondary)] hover:bg-[#EFE8D8]'
                    "
                    :title="
                      (src.sourceRole ?? 'daily') === 'studio'
                        ? '当前为摄影目录（选片与目录树优先置顶），点击切回日常图库'
                        : '当前为日常图库，点击标记为摄影目录（RAW 选片优先）'
                    "
                    @click="library.setScanSourceRole(src.id, (src.sourceRole ?? 'daily') === 'studio' ? 'daily' : 'studio')"
                  >
                    {{ (src.sourceRole ?? 'daily') === 'studio' ? '摄影目录' : '日常图库' }}
                  </button>
                  <button
                    type="button"
                    class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[var(--card-light)] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
                    @click="handleRescanSource(src.pathOrId, src.sourceType)"
                  >
                    增量重扫
                  </button>
                  <button
                    type="button"
                    class="cursor-pointer rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent-red)] hover:bg-[#F5E0D9]"
                    @click="library.removeScanSource(src.id)"
                  >
                    移除
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
