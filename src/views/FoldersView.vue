<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { fetchFolderNodes } from "@/api/commands";
import { useLibraryStore } from "@/stores/library";
import { useSettingsStore } from "@/stores/settings";
import type { FolderNodeDto, ScanSourceRole } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const settingsStore = useSettingsStore();

const roleFilter = ref<"all" | ScanSourceRole>("all");
const loading = ref(false);
const nodes = ref<FolderNodeDto[]>([]);

interface SourceGroup {
  root: FolderNodeDto;
  subfolders: FolderNodeDto[];
}

const groupedSources = computed<SourceGroup[]>(() => {
  const map = new Map<string, SourceGroup>();
  for (const node of nodes.value) {
    if (node.isSourceRoot) {
      map.set(node.sourceRoot, { root: node, subfolders: [] });
    }
  }
  for (const node of nodes.value) {
    if (!node.isSourceRoot) {
      const grp = map.get(node.sourceRoot);
      if (grp) {
        grp.subfolders.push(node);
      }
    }
  }
  return Array.from(map.values());
});

let folderLoadSeq = 0;

async function loadFolders() {
  const seq = ++folderLoadSeq;
  loading.value = true;
  try {
    const result = await fetchFolderNodes(roleFilter.value);
    if (seq !== folderLoadSeq) return;
    nodes.value = result;
  } catch (err) {
    if (seq === folderLoadSeq) {
      library.showToast(`读取文件夹目录失败：${String(err)}`);
    }
  } finally {
    if (seq === folderLoadSeq) {
      loading.value = false;
    }
  }
}

async function toggleRole(node: FolderNodeDto) {
  const nextRole: ScanSourceRole = node.sourceRole === "studio" ? "daily" : "studio";
  await library.setScanSourceRole(node.sourceId, nextRole);
  await loadFolders();
}

function openCulling(node: FolderNodeDto) {
  library.openFolderForCulling({
    sourceRoot: node.sourceRoot,
    relDir: node.isSourceRoot ? null : node.relDir,
    displayName: node.isSourceRoot
      ? node.sourceName
      : `${node.sourceName} / ${node.relDir}`
  });
}

async function promoteAndOpenCulling(node: FolderNodeDto) {
  if (node.sourceRole !== "studio") {
    await library.setScanSourceRole(node.sourceId, "studio");
    await loadFolders();
  }
  openCulling(node);
}

async function rescanSource(node: FolderNodeDto) {
  if (node.sourceType === "photokit") {
    await library.startPhotoKitLibraryScan();
  } else {
    await library.startLocalFolderScan(node.sourceRoot);
  }
}

watch(roleFilter, () => {
  void loadFolders();
});

watch(
  () => library.overview.totalCount,
  () => {
    void loadFolders();
  }
);

onMounted(() => {
  void loadFolders();
});
</script>

<template>
  <div class="flex flex-col gap-4 pb-6">
    <!-- 顶部筛选与操作条 -->
    <div class="flex flex-wrap items-center justify-between gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3">
      <div class="flex flex-wrap items-center gap-2">
        <button
          v-for="tab in [
            { id: 'all', label: '全部目录' },
            { id: 'studio', label: '摄影目录' },
            { id: 'daily', label: '日常图库' }
          ] as const"
          :key="tab.id"
          type="button"
          class="cursor-pointer rounded-full px-3.5 py-1.5 text-[12.5px] font-bold transition"
          :class="
            roleFilter === tab.id
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)] shadow-sm'
              : 'bg-[#FAF6EC] text-[var(--ink-secondary)] hover:bg-[#EFE8D8]'
          "
          @click="roleFilter = tab.id"
        >
          {{ tab.label }}
        </button>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-1.5 text-[12.5px] font-bold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8]"
          @click="loadFolders"
        >
          刷新目录
        </button>
        <button
          type="button"
          class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90"
          @click="settingsStore.openScanSourceModal()"
        >
          + 导入照片源
        </button>
      </div>
    </div>

    <!-- 空状态 -->
    <div
      v-if="!loading && groupedSources.length === 0"
      class="flex flex-col items-center justify-center rounded-[22px] border border-dashed border-[#D3C8B2] bg-[var(--card-light)] px-6 py-16 text-center"
    >
      <div class="text-[16px] font-extrabold text-[var(--ink-primary)]">
        暂无匹配的目录记录
      </div>
      <div class="mt-1.5 max-w-[420px] text-[13px] text-[var(--ink-muted)]">
        导入你的摄影文件夹或移动硬盘后，这里会自动按子目录展开，支持按场次单独选片、评星、导出 XMP 与清理废片。
      </div>
      <button
        type="button"
        class="mt-4 cursor-pointer rounded-full bg-[var(--card-dark)] px-5 py-2 text-[13px] font-bold text-[var(--ink-on-dark)]"
        @click="settingsStore.openScanSourceModal()"
      >
        选择本地文件夹
      </button>
    </div>

    <!-- 按数据源分组展示根目录与子文件夹 -->
    <div
      v-for="group in groupedSources"
      :key="group.root.sourceRoot"
      class="flex flex-col gap-3 rounded-[22px] border border-[var(--card-border)] bg-[var(--card-light)] p-4"
    >
      <!-- 根目录头部 -->
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--divider-light)] pb-3">
        <div class="flex min-w-0 items-center gap-3">
          <div class="h-12 w-12 shrink-0 overflow-hidden rounded-[12px] border border-[var(--card-border)] bg-[#EFE8D8]">
            <img
              v-if="group.root.coverThumbUrl"
              :src="group.root.coverThumbUrl"
              alt=""
              class="h-full w-full object-cover"
              loading="lazy"
            />
          </div>
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="truncate text-[15.5px] font-extrabold text-[var(--ink-primary)]">
                {{ group.root.sourceName }}
              </span>
              <span
                class="rounded-full px-2.5 py-0.5 text-[11px] font-bold"
                :class="
                  group.root.sourceRole === 'studio'
                    ? 'bg-[#FDF6E3] text-[#8E691E] border border-[#DFC27A]'
                    : 'bg-[#F2EDE2] text-[var(--ink-secondary)]'
                "
              >
                {{ group.root.sourceRole === 'studio' ? '摄影目录' : '日常图库' }}
              </span>
              <span
                v-if="group.root.rawCount > 0"
                class="rounded-full bg-[#24221D] px-2 py-0.5 text-[10.5px] font-bold text-[#EBD499]"
              >
                {{ group.root.rawCount }} RAW
              </span>
            </div>
            <div class="mt-0.5 truncate text-[12px] text-[var(--ink-muted)]">
              {{ group.root.sourceRoot }} · {{ group.root.imageCount }} 张图片 · {{ formatBytes(group.root.totalBytes) }}
              <span v-if="group.subfolders.length > 0"> · {{ group.subfolders.length }} 个子文件夹</span>
            </div>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[12px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
            @click="toggleRole(group.root)"
          >
            {{ group.root.sourceRole === 'studio' ? '切为日常图库' : '设为摄影目录' }}
          </button>
          <button
            type="button"
            class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1.5 text-[12px] font-semibold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
            @click="rescanSource(group.root)"
          >
            仅重扫此源
          </button>
          <button
            v-if="group.root.sourceRole === 'studio'"
            type="button"
            class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12px] font-bold text-[var(--ink-on-dark)] hover:opacity-90"
            @click="openCulling(group.root)"
          >
            整源选片
          </button>
        </div>
      </div>

      <!-- 子文件夹卡片网格 -->
      <div
        v-if="group.subfolders.length > 0"
        class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3"
      >
        <div
          v-for="sub in group.subfolders"
          :key="`${sub.sourceRoot}::${sub.relDir}`"
          class="group flex flex-col justify-between gap-2.5 rounded-[16px] border border-[var(--card-border)] bg-[#FAF6EC] p-3 transition hover:border-[#C9B99B] hover:bg-[#FFFDF8] hover:shadow-sm"
        >
          <div class="flex items-start gap-3">
            <div class="h-14 w-14 shrink-0 overflow-hidden rounded-[11px] border border-[var(--card-border)] bg-[#EAE2D0]">
              <img
                v-if="sub.coverThumbUrl"
                :src="sub.coverThumbUrl"
                alt=""
                class="h-full w-full object-cover"
                loading="lazy"
              />
            </div>
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13.5px] font-extrabold text-[var(--ink-primary)]" :title="sub.relDir">
                {{ sub.displayName }}
              </div>
              <div class="mt-0.5 truncate text-[11px] text-[var(--ink-muted)]" :title="sub.relDir">
                {{ sub.relDir }}
              </div>
              <div class="mt-1.5 flex flex-wrap items-center gap-1.5 text-[11px]">
                <span class="rounded-md bg-[#EFE8D8] px-1.5 py-0.5 font-semibold text-[var(--ink-primary)]">
                  {{ sub.imageCount }} 张
                </span>
                <span v-if="sub.rawCount > 0" class="rounded-md bg-[#24221D] px-1.5 py-0.5 font-bold text-[#EBD499]">
                  {{ sub.rawCount }} RAW
                </span>
                <span class="text-[var(--ink-muted)]">{{ formatBytes(sub.totalBytes) }}</span>
              </div>
            </div>
          </div>

          <div class="flex items-center justify-between border-t border-[#EAE2D0] pt-2 text-[11.5px]">
            <div class="flex items-center gap-2 text-[var(--ink-secondary)]">
              <span v-if="sub.culledCount > 0">
                <strong class="text-[#A87616]">{{ sub.star5Count }}</strong> 5★ ·
                <strong class="text-[#7D6628]">{{ sub.star4Count }}</strong> 4★ ·
                <strong class="text-[var(--accent-red)]">{{ sub.rejectCount }}</strong> 废片
              </span>
              <span v-else class="text-[var(--ink-muted)]">尚未自动选片</span>
            </div>
            <button
              v-if="sub.sourceRole === 'studio'"
              type="button"
              class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3 py-1 text-[11.5px] font-bold text-[var(--ink-on-dark)] transition hover:opacity-90"
              @click="openCulling(sub)"
            >
              进入选片
            </button>
            <button
              v-else
              type="button"
              class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-primary)] transition hover:bg-[#EFE8D8]"
              @click="promoteAndOpenCulling(sub)"
            >
              设为摄影并选片
            </button>
          </div>
        </div>
      </div>

      <div v-else class="text-[12px] text-[var(--ink-muted)]">
        {{
          group.root.sourceRole === "studio"
            ? "该数据源下的照片直接位于根目录（无二级子文件夹），点击右上角“整源选片”即可开始。"
            : "日常图库不进入摄影选片，点击右上角“设为摄影目录”后即可开始选片。"
        }}
      </div>
    </div>
  </div>
</template>
