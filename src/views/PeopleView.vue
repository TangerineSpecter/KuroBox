<script setup lang="ts">
import { onMounted, ref, watch } from "vue";
import {
  fetchPortraitOverview,
  invokeMergePersons,
  invokeRenamePerson
} from "@/api/commands";
import { useLibraryStore } from "@/stores/library";
import type { PersonDto, PortraitOverviewDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();

const loading = ref(false);
const selectedPersonId = ref<number | null>(null);
const onlyStar4plus = ref(false);
const editingPersonId = ref<number | null>(null);
const editingName = ref("");

const overview = ref<PortraitOverviewDto>({
  totalPortraitCount: 0,
  rawPortraitCount: 0,
  star4plusPortraitCount: 0,
  closedEyeCount: 0,
  persons: [],
  recentPortraits: []
});

async function loadData() {
  loading.value = true;
  try {
    overview.value = await fetchPortraitOverview({
      personId: selectedPersonId.value,
      onlyStar4plus: onlyStar4plus.value,
      limit: 120
    });
  } catch (err) {
    library.showToast(`读取人物管理数据失败：${String(err)}`);
  } finally {
    loading.value = false;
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

async function handleMerge(sourceId: number, targetId: number) {
  try {
    await invokeMergePersons(sourceId, targetId);
    if (selectedPersonId.value === sourceId) {
      selectedPersonId.value = targetId;
    }
    library.showToast("已合并人物分组");
    await loadData();
  } catch (err) {
    library.showToast(`合并失败：${String(err)}`);
  }
}

function jumpToPortraitCulling(sourceRoot: string, relDir: string) {
  library.openFolderForCulling({
    sourceRoot: sourceRoot || null,
    relDir: relDir || null,
    displayName: relDir ? relDir : "人像精选"
  });
}

watch([selectedPersonId, onlyStar4plus], () => {
  void loadData();
});

onMounted(() => {
  void loadData();
});
</script>

<template>
  <div class="flex flex-col gap-4 pb-6">
    <!-- 顶部人像统计 Bento 卡片 -->
    <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
      <div class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="text-[12px] font-bold text-[var(--ink-muted)]">已识别人像照片</div>
        <div class="serif-num mt-1 text-[26px] font-extrabold text-[var(--ink-primary)]">
          {{ overview.totalPortraitCount }}
        </div>
      </div>
      <div class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="text-[12px] font-bold text-[var(--ink-muted)]">人像 RAW 原片</div>
        <div class="serif-num mt-1 text-[26px] font-extrabold text-[var(--ink-primary)]">
          {{ overview.rawPortraitCount }}
        </div>
      </div>
      <div class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="text-[12px] font-bold text-[var(--ink-muted)]">4★+ 精选人像</div>
        <div class="serif-num mt-1 text-[26px] font-extrabold text-[#A87616]">
          {{ overview.star4plusPortraitCount }}
        </div>
      </div>
      <div class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="text-[12px] font-bold text-[var(--ink-muted)]">检测到闭眼待排查</div>
        <div class="serif-num mt-1 text-[26px] font-extrabold text-[var(--accent-red)]">
          {{ overview.closedEyeCount }}
        </div>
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
            <select
              v-if="overview.persons.length > 1"
              class="cursor-pointer bg-transparent text-[11px] outline-none"
              @change="handleMerge(person.id, Number(($event.target as HTMLSelectElement).value))"
            >
              <option value="">合并到…</option>
              <option
                v-for="target in overview.persons.filter((p) => p.id !== person.id)"
                :key="target.id"
                :value="target.id"
              >
                {{ target.name }}
              </option>
            </select>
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
        <div class="text-[15px] font-extrabold text-[var(--ink-primary)]">
          人像照片（{{ overview.recentPortraits.length }}）
        </div>
        <label class="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[12px] font-semibold text-[var(--ink-primary)]">
          <input v-model="onlyStar4plus" type="checkbox" class="accent-[#24221D]" />
          <span>仅看 4★+ 精选</span>
        </label>
      </div>

      <div
        v-if="!loading && overview.recentPortraits.length === 0"
        class="py-12 text-center text-[13px] text-[var(--ink-muted)]"
      >
        暂未发现人像照片。可在「摄影选片」中对人像目录运行一次自动评星与题材识别。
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
  </div>
</template>
