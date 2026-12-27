<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  fetchPortraitOverview,
  invokeMergePersons,
  invokeRenamePerson
} from "@/api/commands";
import KuroSelect from "@/components/common/KuroSelect.vue";
import { useLibraryStore } from "@/stores/library";
import type { PersonDto, PortraitOverviewDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

type PortraitQuickFilter = "all" | "star4plus" | "raw" | "closed_eye";

const library = useLibraryStore();

const loading = ref(false);
const selectedPersonId = ref<number | null>(null);
const quickFilter = ref<PortraitQuickFilter>("all");
const editingPersonId = ref<number | null>(null);
const editingName = ref("");
const merging = ref(false);
const pendingMerge = ref<{ source: PersonDto; target: PersonDto } | null>(null);

const overview = ref<PortraitOverviewDto>({
  totalPortraitCount: 0,
  rawPortraitCount: 0,
  star4plusPortraitCount: 0,
  closedEyeCount: 0,
  persons: [],
  recentPortraits: []
});

function formatShare(count: number, total: number): string {
  if (total <= 0 || count <= 0) return "0%";
  const pct = (count / total) * 100;
  if (pct < 0.1) return "<0.1%";
  if (pct < 10) return `${pct.toFixed(1)}%`;
  return `${Math.round(pct)}%`;
}

const star4plusBarWidth = computed(() => {
  const total = Math.max(0, overview.value.totalPortraitCount);
  const count = Math.max(0, overview.value.star4plusPortraitCount);
  return total > 0 ? Math.min(100, (count / total) * 100) : 0;
});

const closedEyeBarWidth = computed(() => {
  const total = Math.max(0, overview.value.totalPortraitCount);
  const count = Math.max(0, overview.value.closedEyeCount);
  return total > 0
    ? Math.min(Math.max(0, 100 - star4plusBarWidth.value), (count / total) * 100)
    : 0;
});

const selectedPersonName = computed(() => {
  if (selectedPersonId.value === null) return null;
  return overview.value.persons.find((p) => p.id === selectedPersonId.value)?.name ?? null;
});

const emptyStateMessage = computed(() => {
  if (quickFilter.value === "star4plus") {
    return "当前范围内暂无 4★+ 精选人像，可在「摄影选片」中自动评星或手动标星。";
  }
  if (quickFilter.value === "raw") {
    return "当前范围内暂未发现人像 RAW 原片。";
  }
  if (quickFilter.value === "closed_eye") {
    return "当前范围内未检出闭眼人像。";
  }
  return "暂未发现人像照片。可在「摄影选片」中对人像目录运行一次自动评星与题材识别。";
});

function toggleQuickFilter(target: PortraitQuickFilter) {
  if (target === "all" || quickFilter.value === target) {
    quickFilter.value = "all";
  } else {
    quickFilter.value = target;
  }
}

let peopleLoadSeq = 0;

async function loadData() {
  const seq = ++peopleLoadSeq;
  loading.value = true;
  try {
    const result = await fetchPortraitOverview({
      personId: selectedPersonId.value,
      onlyStar4plus: quickFilter.value === "star4plus",
      onlyRaw: quickFilter.value === "raw",
      onlyClosedEye: quickFilter.value === "closed_eye",
      limit: 120
    });
    if (seq !== peopleLoadSeq) return;
    overview.value = result;
  } catch (err) {
    if (seq === peopleLoadSeq) {
      library.showToast(`读取人物管理数据失败：${String(err)}`);
    }
  } finally {
    if (seq === peopleLoadSeq) {
      loading.value = false;
    }
  }
}

function startRename(person: PersonDto) {
  editingPersonId.value = person.id;
  editingName.value = person.name;
}

async function submitRename(personId: number) {
  const next = editingName.value.trim();
  if (!next) return;
  try {
    await invokeRenamePerson(personId, next);
    editingPersonId.value = null;
    library.showToast(`已重命名为「${next}」`);
    await loadData();
  } catch (err) {
    library.showToast(`重命名失败：${String(err)}`);
  }
}

function requestMergeById(source: PersonDto, targetId: number) {
  if (!targetId || targetId === source.id) return;
  const target = overview.value.persons.find((p) => p.id === targetId);
  if (!target) return;
  pendingMerge.value = { source, target };
}

async function confirmMerge() {
  if (!pendingMerge.value || merging.value) return;
  const { source, target } = pendingMerge.value;
  merging.value = true;
  try {
    await invokeMergePersons(source.id, target.id);
    const changedSelected = selectedPersonId.value === source.id;
    pendingMerge.value = null;
    library.showToast(`已将「${source.name}」合并至「${target.name}」`);
    if (changedSelected) {
      // 修改 selectedPersonId 会由 watch 自动触发 loadData，避免重复请求
      selectedPersonId.value = target.id;
    } else {
      await loadData();
    }
  } catch (err) {
    library.showToast(`合并失败：${String(err)}`);
  } finally {
    merging.value = false;
  }
}

function handleKeyDown(e: KeyboardEvent) {
  if (e.defaultPrevented || e.isComposing) return;
  if (e.key === "Escape" && pendingMerge.value && !merging.value) {
    e.preventDefault();
    pendingMerge.value = null;
  }
}

function jumpToPortraitCulling(sourceRoot: string, relDir: string) {
  const source = library.scanSources.find((s) => s.pathOrId === sourceRoot);
  if (!source || (source.sourceRole ?? "daily") !== "studio") {
    library.showToast("该照片属于日常图库，摄影选片仅处理摄影目录；如需选片请先在「文件夹目录」将其设为摄影目录");
    return;
  }
  library.openFolderForCulling({
    sourceRoot: sourceRoot || null,
    relDir: relDir || null,
    displayName: relDir ? relDir : "人像精选"
  });
}

watch([selectedPersonId, quickFilter], () => {
  void loadData();
});

onMounted(() => {
  window.addEventListener("keydown", handleKeyDown);
  void loadData();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeyDown);
});
</script>

<template>
  <div class="flex flex-col gap-4 pb-6">
    <!-- 顶部人像统计非对称 Bento 卡片（暗房墨黑 + 鎏金 + 暖纸底片 + 朱砂红） -->
    <div class="grid grid-cols-1 items-stretch gap-3 md:grid-cols-[1.22fr_1fr]">
      <!-- 左侧：墨黑暗房主卡（已识别人像照片） -->
      <button
        type="button"
        class="relative flex min-h-[178px] cursor-pointer flex-col justify-between overflow-hidden rounded-[20px] bg-[var(--card-dark)] px-5 py-4 text-left text-[var(--ink-on-dark)] shadow-[0_6px_18px_rgba(28,27,23,0.12)] transition hover:-translate-y-[1px] hover:bg-[var(--card-dark-hover)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent-gold)]"
        :class="
          quickFilter === 'all'
            ? 'ring-1 ring-[var(--accent-gold)]/45'
            : ''
        "
        @click="toggleQuickFilter('all')"
      >
        <!-- 右上角极简人像取景框水印 -->
        <svg
          width="112"
          height="112"
          viewBox="0 0 112 112"
          fill="none"
          aria-hidden="true"
          class="pointer-events-none absolute right-4 top-3.5 opacity-25"
        >
          <path d="M18 32V20C18 18.9 18.9 18 20 18H32" stroke="#D6B86C" stroke-width="2" stroke-linecap="round" />
          <path d="M80 18H92C93.1 18 94 18.9 94 20V32" stroke="#D6B86C" stroke-width="2" stroke-linecap="round" />
          <path d="M94 80V92C94 93.1 93.1 94 92 94H80" stroke="#D6B86C" stroke-width="2" stroke-linecap="round" />
          <path d="M32 94H20C18.9 94 18 93.1 18 92V80" stroke="#D6B86C" stroke-width="2" stroke-linecap="round" />
          <circle cx="56" cy="44" r="14" stroke="#D6B86C" stroke-width="2" />
          <path d="M31 84C34 69 44 63 56 63C68 63 78 69 81 84" stroke="#D6B86C" stroke-width="2" stroke-linecap="round" />
        </svg>

        <div class="relative z-[1]">
          <div class="flex items-center gap-2">
            <span class="text-[12.5px] font-medium text-[var(--ink-on-dark-muted)]">
              已识别人像照片
            </span>
            <span
              class="rounded-full px-2 py-0.5 text-[10.5px] font-semibold"
              :class="
                quickFilter === 'all'
                  ? 'bg-white/10 text-[var(--accent-gold)]'
                  : 'bg-[#FAF6EE]/15 text-[var(--ink-on-dark)]'
              "
            >
              {{ quickFilter === "all" ? "全部视图" : "恢复全部人像 ›" }}
            </span>
          </div>

          <div class="mt-2.5 flex items-baseline gap-2">
            <span class="serif-num text-[40px] leading-[1.05] text-[var(--ink-on-dark)]">
              {{ overview.totalPortraitCount.toLocaleString() }}
            </span>
            <span class="text-[13px] text-[var(--ink-on-dark-muted)]">张</span>
          </div>
        </div>

        <div class="relative z-[1] mt-4">
          <div class="flex h-[6px] w-full overflow-hidden rounded-full bg-[#33302A]">
            <div
              class="h-full bg-[var(--accent-gold-bar)] transition-all duration-300"
              :style="{ width: `${star4plusBarWidth}%` }"
            ></div>
            <div
              class="h-full bg-[var(--accent-red)] transition-all duration-300"
              :style="{ width: `${closedEyeBarWidth}%` }"
            ></div>
          </div>

          <div class="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1 text-[11.5px] text-[var(--ink-on-dark-muted)]">
            <span class="inline-flex items-center gap-1.5">
              <i class="h-2 w-2 rounded-full bg-[var(--accent-gold-bar)]"></i>
              4★+ 精选 {{ formatShare(overview.star4plusPortraitCount, overview.totalPortraitCount) }}
            </span>
            <span class="inline-flex items-center gap-1.5">
              <i class="h-2 w-2 rounded-full bg-[#E8DFCC]/70"></i>
              RAW 原片 {{ formatShare(overview.rawPortraitCount, overview.totalPortraitCount) }}
            </span>
            <span v-if="overview.persons.length > 0" class="inline-flex items-center gap-1.5">
              <i class="h-2 w-2 rounded-full bg-[var(--accent-red)]"></i>
              已建 {{ overview.persons.length }} 个人物组
            </span>
            <span v-else class="inline-flex items-center gap-1.5">
              <i class="h-2 w-2 rounded-full bg-[var(--accent-red)]"></i>
              支持选片与闭眼排查
            </span>
          </div>
        </div>
      </button>

      <!-- 右侧：两行三卡组合 -->
      <div class="flex flex-col gap-3">
        <!-- 上排两列：鎏金 4★+ 精选 + 暖纸 RAW 底片 -->
        <div class="grid flex-1 grid-cols-2 gap-3">
          <button
            type="button"
            class="flex cursor-pointer flex-col justify-between rounded-[20px] bg-[var(--accent-gold)] px-4 py-3.5 text-left text-[var(--ink-primary)] transition hover:-translate-y-[1px] hover:shadow-[0_6px_14px_rgba(45,38,26,0.12)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--card-dark)]"
            :class="
              quickFilter === 'star4plus'
                ? 'ring-2 ring-[var(--card-dark)] ring-offset-2 ring-offset-[var(--bg-paper)]'
                : ''
            "
            @click="toggleQuickFilter('star4plus')"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-[12.5px] font-bold text-[var(--ink-primary)]/90">
                4★+ 精选人像
              </span>
              <svg
                width="15"
                height="15"
                viewBox="0 0 24 24"
                fill="currentColor"
                aria-hidden="true"
                class="shrink-0 text-[var(--ink-primary)]/85"
              >
                <path d="M12 2.6l2.85 5.77 6.37.93-4.61 4.49 1.09 6.35L12 17.14l-5.7 3 1.09-6.35-4.61-4.49 6.37-.93L12 2.6z" />
              </svg>
            </div>
            <div class="mt-2.5 flex items-baseline gap-1.5">
              <span class="serif-num text-[28px] leading-none text-[var(--ink-primary)]">
                {{ overview.star4plusPortraitCount.toLocaleString() }}
              </span>
              <span class="text-[12px] font-semibold text-[var(--ink-primary)]/70">
                {{ formatShare(overview.star4plusPortraitCount, overview.totalPortraitCount) }}
              </span>
            </div>
            <div class="mt-2 text-[11.5px] font-medium text-[var(--ink-primary)]/75">
              {{ quickFilter === "star4plus" ? "筛选中 · 点击恢复" : "仅看高星成片 ›" }}
            </div>
          </button>

          <button
            type="button"
            class="flex cursor-pointer flex-col justify-between rounded-[20px] border bg-[var(--card-light)] px-4 py-3.5 text-left text-[var(--ink-primary)] transition hover:-translate-y-[1px] hover:border-[#C9B99B] hover:bg-[#FFFDF8] hover:shadow-[0_6px_14px_rgba(45,38,26,0.07)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--card-dark)]"
            :class="
              quickFilter === 'raw'
                ? 'border-[var(--card-dark)] ring-2 ring-[var(--card-dark)]/15'
                : 'border-[var(--card-border)]'
            "
            @click="toggleQuickFilter('raw')"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-[12.5px] font-bold text-[var(--ink-secondary)]">
                人像 RAW 原片
              </span>
              <span class="shrink-0 rounded bg-[#24221D] px-1.5 py-0.5 text-[10px] font-bold text-[#EBD499]">
                RAW
              </span>
            </div>
            <div class="mt-2.5 flex items-baseline gap-1.5">
              <span class="serif-num text-[28px] leading-none text-[var(--ink-primary)]">
                {{ overview.rawPortraitCount.toLocaleString() }}
              </span>
              <span class="text-[12px] font-semibold text-[var(--ink-muted)]">
                {{ formatShare(overview.rawPortraitCount, overview.totalPortraitCount) }}
              </span>
            </div>
            <div class="mt-2 text-[11.5px] font-medium text-[var(--ink-muted)]">
              {{ quickFilter === "raw" ? "筛选中 · 点击恢复" : "仅看后期底片 ›" }}
            </div>
          </button>
        </div>

        <!-- 下排全宽横条卡：闭眼待排查（有待排查时用朱砂砖红告警） -->
        <button
          type="button"
          :disabled="overview.closedEyeCount === 0 && quickFilter !== 'closed_eye'"
          class="flex items-center justify-between gap-3 rounded-[20px] px-4 py-3.5 text-left transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--card-dark)] disabled:cursor-default"
          :class="[
            overview.closedEyeCount > 0
              ? 'cursor-pointer bg-[var(--accent-red)] text-[#FAF6EE] hover:-translate-y-[1px] hover:bg-[var(--accent-red-dark)] hover:shadow-[0_6px_14px_rgba(45,38,26,0.14)]'
              : 'border border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-primary)]',
            quickFilter === 'closed_eye'
              ? 'ring-2 ring-[var(--card-dark)] ring-offset-2 ring-offset-[var(--bg-paper)]'
              : ''
          ]"
          @click="toggleQuickFilter('closed_eye')"
        >
          <div class="flex min-w-0 items-center gap-3">
            <div
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full"
              :class="overview.closedEyeCount > 0 ? 'bg-white/15' : 'bg-[#EFE8D8] text-[var(--ink-secondary)]'"
            >
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M3 10.5c2.2 3.3 5.3 5 9 5s6.8-1.7 9-5" />
                <path d="M7.5 14.5l-1.5 2.5" />
                <path d="M12 15.5v2.8" />
                <path d="M16.5 14.5l1.5 2.5" />
              </svg>
            </div>
            <div class="min-w-0">
              <div class="text-[14px] leading-snug font-bold">
                {{ overview.closedEyeCount > 0 ? "检测到闭眼待排查" : "闭眼排查状态良好" }}
              </div>
              <div
                class="mt-0.5 truncate text-[11.5px]"
                :class="overview.closedEyeCount > 0 ? 'text-[#FAF6EE]/85' : 'text-[var(--ink-muted)]'"
              >
                <template v-if="overview.closedEyeCount > 0">
                  {{ quickFilter === "closed_eye" ? "正在筛选闭眼照片 · 点击恢复" : "点击快速筛出待排查照片" }}
                </template>
                <template v-else>暂未检出闭眼人像</template>
              </div>
            </div>
          </div>

          <div class="flex shrink-0 items-baseline gap-1.5">
            <span class="serif-num text-[28px] leading-none">
              {{ overview.closedEyeCount.toLocaleString() }}
            </span>
            <span
              class="text-[12px] font-semibold"
              :class="overview.closedEyeCount > 0 ? 'text-[#FAF6EE]/85' : 'text-[var(--ink-muted)]'"
            >
              张
            </span>
            <span
              v-if="overview.closedEyeCount > 0"
              class="ml-0.5 text-[15px] font-bold text-[#FAF6EE]/85"
              aria-hidden="true"
            >
              ›
            </span>
          </div>
        </button>
      </div>
    </div>

    <!-- 人物分组区 -->
    <div class="rounded-[22px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex flex-wrap items-center justify-between gap-2 pb-3">
        <div>
          <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">人物分组</div>
          <div class="text-[12px] text-[var(--ink-muted)]">
            支持按人物筛选高星成片、重命名与合并同一人物
          </div>
        </div>
        <button
          v-if="selectedPersonId !== null"
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-bold text-[var(--ink-primary)]"
          @click="selectedPersonId = null"
        >
          查看全部人像
        </button>
      </div>

      <div v-if="overview.persons.length > 0" class="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
        <div
          v-for="person in overview.persons"
          :key="person.id"
          class="flex flex-col gap-2 rounded-[16px] border p-3 transition"
          :class="
            selectedPersonId === person.id
              ? 'border-[var(--card-dark)] bg-[#FFFDF7]'
              : 'border-[var(--card-border)] bg-[#FAF6EC] hover:border-[#C7B697]'
          "
        >
          <button
            type="button"
            class="flex cursor-pointer items-center gap-2.5 text-left"
            @click="selectedPersonId = selectedPersonId === person.id ? null : person.id"
          >
            <div class="h-11 w-11 shrink-0 overflow-hidden rounded-full border border-[var(--card-border)] bg-[#E7DFCE]">
              <img v-if="person.coverThumbUrl" :src="person.coverThumbUrl" alt="" class="h-full w-full object-cover" />
            </div>
            <div class="min-w-0">
              <div class="truncate text-[13.5px] font-extrabold text-[var(--ink-primary)]">
                {{ person.name }}
              </div>
              <div class="text-[11px] text-[var(--ink-muted)]">
                {{ person.photoCount }} 张 · {{ person.star4plusCount }} 张 4★+
              </div>
            </div>
          </button>

          <div v-if="editingPersonId === person.id" class="flex items-center gap-1">
            <input
              v-model="editingName"
              type="text"
              class="min-w-0 flex-1 rounded-lg border border-[var(--card-border)] bg-white px-2 py-1 text-[12px] outline-none"
              @keyup.enter="submitRename(person.id)"
            />
            <button
              type="button"
              class="cursor-pointer rounded-lg bg-[var(--card-dark)] px-2 py-1 text-[11px] font-bold text-white"
              @click="submitRename(person.id)"
            >
              保存
            </button>
          </div>
          <div v-else class="flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
            <button type="button" class="cursor-pointer hover:text-[var(--ink-primary)]" @click="startRename(person)">
              重命名
            </button>
            <KuroSelect
              v-if="overview.persons.length > 1"
              :model-value="null"
              placeholder="合并到…"
              variant="ghost"
              align="right"
              :menu-min-width="156"
              :options="
                overview.persons
                  .filter((p) => p.id !== person.id)
                  .map((target) => ({
                    value: target.id,
                    label: target.name,
                    badge: `${target.photoCount}张`
                  }))
              "
              @update:model-value="(val) => requestMergeById(person, Number(val))"
            />
          </div>
        </div>
      </div>

      <div
        v-else
        class="rounded-[14px] border border-dashed border-[#D3C8B2] bg-[#FAF6EC] px-4 py-3.5 text-[12.5px] leading-relaxed text-[var(--ink-secondary)]"
      >
        当前尚未生成跨照片身份聚类（已完成人物表与人脸特征库架构准备，可随时在扩展模型中接入本地人脸特征包进行跨文件夹同一人物聚类）。下方已自动汇集所有人像题材与人脸检出照片，支持直接按 4★+ 精选或进入选片工作台精筛。
      </div>
    </div>

    <!-- 人像精选列表 -->
    <div class="flex flex-col gap-3 rounded-[22px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">
            {{ selectedPersonName ? `${selectedPersonName} 的人像照片` : "人像照片" }}（{{ overview.recentPortraits.length }}）
          </div>
          <span
            v-if="quickFilter !== 'all'"
            class="rounded-full bg-[#EFE8D8] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)]"
          >
            {{
              quickFilter === "star4plus"
                ? "筛选：4★+ 精选"
                : quickFilter === "raw"
                  ? "筛选：RAW 原片"
                  : "筛选：闭眼待排查"
            }}
          </span>
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="pill in [
              { id: 'all', label: '全部', count: overview.totalPortraitCount },
              { id: 'star4plus', label: '4★+ 精选', count: overview.star4plusPortraitCount },
              { id: 'raw', label: 'RAW 原片', count: overview.rawPortraitCount },
              { id: 'closed_eye', label: '闭眼待排查', count: overview.closedEyeCount }
            ] as const"
            :key="pill.id"
            type="button"
            :disabled="pill.id === 'closed_eye' && pill.count === 0 && quickFilter !== 'closed_eye'"
            class="cursor-pointer rounded-full px-3 py-1 text-[12px] font-bold transition disabled:cursor-default disabled:opacity-45"
            :class="
              quickFilter === pill.id
                ? pill.id === 'closed_eye'
                  ? 'bg-[var(--accent-red)] text-[#FAF6EE]'
                  : pill.id === 'star4plus'
                    ? 'bg-[var(--accent-gold)] text-[var(--ink-primary)]'
                    : 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                : 'border border-[var(--card-border)] bg-[#FAF6EC] text-[var(--ink-secondary)] hover:bg-[#EFE8D8]'
            "
            @click="quickFilter = pill.id"
          >
            {{ pill.label }} <span class="opacity-75">{{ pill.count }}</span>
          </button>
        </div>
      </div>

      <div
        v-if="!loading && overview.recentPortraits.length === 0"
        class="flex flex-col items-center gap-3 py-12 text-center text-[13px] text-[var(--ink-muted)]"
      >
        <div>{{ emptyStateMessage }}</div>
        <button
          v-if="quickFilter !== 'all'"
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-1.5 text-[12px] font-bold text-[var(--ink-primary)] hover:bg-[#EFE8D8]"
          @click="quickFilter = 'all'"
        >
          查看全部人像
        </button>
      </div>

      <div v-else class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
        <div
          v-for="item in overview.recentPortraits"
          :key="item.id"
          class="flex cursor-pointer flex-col overflow-hidden rounded-[15px] border border-[var(--card-border)] bg-[#FAF6EC] transition hover:border-[#C5B494]"
          @click="jumpToPortraitCulling(item.sourceRoot, item.relDir)"
        >
          <div class="relative aspect-[4/3] w-full overflow-hidden bg-[#1D1C18]">
            <img :src="item.thumbUrl" :alt="item.filename" class="h-full w-full object-cover" loading="lazy" />
            <span v-if="item.isRaw" class="absolute left-2 top-2 rounded bg-[#24221D]/90 px-1.5 py-0.5 text-[10px] font-bold text-[#EBD499]">
              RAW
            </span>
            <span v-if="item.hasClosedEye" class="absolute right-2 top-2 rounded bg-[#B94632] px-1.5 py-0.5 text-[10px] font-bold text-white">
              闭眼
            </span>
            <span
              v-if="item.effectiveRating > 0"
              class="absolute bottom-2 right-2 rounded-full bg-black/70 px-2 py-0.5 text-[10.5px] font-bold text-[#F4CA64]"
            >
              {{ "★".repeat(item.effectiveRating) }}
            </span>
          </div>
          <div class="flex items-center justify-between gap-2 px-2.5 py-2 text-[11.5px]">
            <span class="truncate font-bold text-[var(--ink-primary)]">{{ item.filename }}</span>
            <span class="shrink-0 text-[var(--ink-muted)]">{{ formatBytes(item.fileSize) }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- 合并人物二次确认弹窗 -->
    <Teleport to="body">
      <div
        v-if="pendingMerge"
        data-modal-open="true"
        class="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(24,22,18,0.5)] p-4 backdrop-blur-[2px]"
        role="dialog"
        aria-modal="true"
        @click.self="!merging && (pendingMerge = null)"
      >
        <div class="w-full max-w-[400px] rounded-[22px] border border-[var(--card-border)] bg-[var(--bg-paper)] p-5 shadow-2xl">
          <div class="text-[16px] font-extrabold text-[var(--ink-primary)]">
            确认合并人物分组
          </div>
          <div class="mt-2 text-[13px] leading-relaxed text-[var(--ink-secondary)]">
            将「<strong>{{ pendingMerge.source.name }}</strong>」（{{ pendingMerge.source.photoCount }} 张）合并到「<strong>{{ pendingMerge.target.name }}</strong>」下？合并后原分组将被移除，不可直接撤销。
          </div>
          <div class="mt-5 flex justify-end gap-2">
            <button
              type="button"
              :disabled="merging"
              class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-4 py-1.5 text-[12.5px] font-semibold text-[var(--ink-primary)] disabled:opacity-50"
              @click="!merging && (pendingMerge = null)"
            >
              取消
            </button>
            <button
              type="button"
              :disabled="merging"
              class="cursor-pointer rounded-full bg-[var(--card-dark)] px-4 py-1.5 text-[12.5px] font-bold text-[var(--ink-on-dark)] hover:opacity-90 disabled:opacity-50"
              @click="confirmMerge"
            >
              {{ merging ? "合并中…" : "确认合并" }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>
