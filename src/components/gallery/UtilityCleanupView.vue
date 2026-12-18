<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import UtilityCategoryCard, {
  type UtilityCardGroup
} from "@/components/gallery/UtilityCategoryCard.vue";
import { useLightboxStore } from "@/stores/lightbox";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

const props = defineProps<{
  items: MediaAssetDto[];
}>();

const emit = defineEmits<{
  clean: [targets: MediaAssetDto[], category: string];
}>();

const lightbox = useLightboxStore();

const BUCKET_META: Array<Omit<UtilityCardGroup, "items">> = [
  {
    key: "expired_voucher",
    title: "过期凭证与临时截图",
    desc: "OCR 命中取件码 / 取餐号 / 验证码且超过 30 天",
    badgeColor: "#A95140"
  },
  {
    key: "qrcode",
    title: "二维码与临时备忘",
    desc: "大占比条码或核销码 · 无人脸 · 超过 14 天",
    badgeColor: "#3C5D7A"
  },
  {
    key: "blurry",
    title: "口袋误拍与严重模糊",
    desc: "仅检测实拍照片：严重失焦、模糊或过曝/死黑（已排除截图与动图）",
    badgeColor: "#785C24"
  },
  {
    key: "old_screenshot",
    title: "超期普通截图",
    desc: "超过 90 天且未收藏的历史系统截图",
    badgeColor: "#6E5A7A"
  },
  {
    key: "long_or_web",
    title: "长截图与网图",
    desc: "纵向滚动长截图（高宽比 ≥ 3.5）或社交平台转发保存的网图",
    badgeColor: "#5C6F5B"
  },
  {
    key: "document",
    title: "文档、白板与小票",
    desc: "可能包含报销单、白板笔记与小票，请人工确认后处理",
    badgeColor: "#4A463E"
  },
  {
    key: "short_video",
    title: "误触短视频",
    desc: "时长 ≤ 2 秒的偶发误触视频",
    badgeColor: "#3C5D7A"
  },
  {
    key: "meme",
    title: "低清表情包与梗图",
    desc: "长边小于 600px 且无相机 EXIF",
    badgeColor: "#8C6B4F"
  }
];

const selectedIds = ref<Set<number>>(new Set());

watch(
  () => props.items,
  (list) => {
    const validIds = new Set(list.map((i) => i.id));
    const next = new Set<number>();
    for (const id of selectedIds.value) {
      if (validIds.has(id)) next.add(id);
    }
    selectedIds.value = next;
  },
  { immediate: true }
);

const groupedCards = computed<UtilityCardGroup[]>(() => {
  const buckets = new Map<string, MediaAssetDto[]>();
  for (const item of props.items) {
    const key = item.utilityCategory || "document";
    let list = buckets.get(key);
    if (!list) {
      list = [];
      buckets.set(key, list);
    }
    list.push(item);
  }
  return BUCKET_META.map((meta) => ({
    ...meta,
    items: buckets.get(meta.key) ?? []
  })).filter((g) => g.items.length > 0);
});

const selectedItems = computed(() =>
  props.items.filter((i) => selectedIds.value.has(i.id))
);

const selectedBytes = computed(() =>
  selectedItems.value.reduce((acc, i) => acc + i.fileSize, 0)
);

const selectedCountByGroup = computed<Record<string, number>>(() => {
  const counts: Record<string, number> = {};
  if (selectedIds.value.size === 0) return counts;
  for (const item of props.items) {
    if (!selectedIds.value.has(item.id)) continue;
    const key = item.utilityCategory || "document";
    counts[key] = (counts[key] ?? 0) + 1;
  }
  return counts;
});

function toggle(id: number) {
  const next = new Set(selectedIds.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selectedIds.value = next;
}

function selectAllInGroup(group: UtilityCardGroup) {
  const next = new Set(selectedIds.value);
  for (const item of group.items) {
    next.add(item.id);
  }
  selectedIds.value = next;
}

function clearGroupSelection(group: UtilityCardGroup) {
  const next = new Set(selectedIds.value);
  for (const item of group.items) {
    next.delete(item.id);
  }
  selectedIds.value = next;
}

function clearAllSelections() {
  if (selectedIds.value.size === 0) return;
  selectedIds.value = new Set();
}

function openUtilityLightbox(group: UtilityCardGroup, index: number) {
  lightbox.open({
    title: group.title,
    entries: group.items.map((asset) => ({ asset })),
    startIndex: index,
    isSelected: (id) => selectedIds.value.has(id),
    onToggleSelect: toggle
  });
}

const railRef = ref<HTMLElement | null>(null);
const pillStripRef = ref<HTMLElement | null>(null);
const canScrollLeft = ref(false);
const canScrollRight = ref(false);
const activeGroupKey = ref<string>("");

function syncRailScrollState() {
  const rail = railRef.value;
  if (!rail) {
    canScrollLeft.value = false;
    canScrollRight.value = false;
    return;
  }

  const maxScroll = Math.max(0, rail.scrollWidth - rail.clientWidth);
  canScrollLeft.value = rail.scrollLeft > 4;
  canScrollRight.value = rail.scrollLeft < maxScroll - 4;

  const cards = Array.from(rail.querySelectorAll<HTMLElement>("[data-group-key]"));
  if (cards.length === 0) {
    activeGroupKey.value = "";
    return;
  }

  if (maxScroll <= 0) {
    const valid = cards.some((el) => el.dataset.groupKey === activeGroupKey.value);
    if (!valid) {
      activeGroupKey.value = cards[0]?.dataset.groupKey ?? "";
    }
    return;
  }

  // 按滚动进度将焦点从首张卡片中心线性映射到末张卡片中心，确保划到底一定命中最后一个分类
  const progress = Math.min(1, Math.max(0, rail.scrollLeft / maxScroll));
  const firstCard = cards[0]!;
  const lastCard = cards[cards.length - 1]!;
  const firstCenter = firstCard.offsetLeft + firstCard.offsetWidth / 2;
  const lastCenter = lastCard.offsetLeft + lastCard.offsetWidth / 2;
  const focalX = firstCenter + progress * (lastCenter - firstCenter);

  let closestKey = firstCard.dataset.groupKey ?? "";
  let minDistance = Number.POSITIVE_INFINITY;
  for (const card of cards) {
    const center = card.offsetLeft + card.offsetWidth / 2;
    const dist = Math.abs(center - focalX);
    if (dist < minDistance) {
      minDistance = dist;
      closestKey = card.dataset.groupKey ?? closestKey;
    }
  }
  activeGroupKey.value = closestKey;
}

function scrollRailBy(delta: number) {
  railRef.value?.scrollBy({ left: delta, behavior: "smooth" });
}

function scrollToCard(key: string) {
  const rail = railRef.value;
  if (!rail) return;
  const cards = Array.from(rail.querySelectorAll<HTMLElement>("[data-group-key]"));
  const idx = cards.findIndex((el) => el.dataset.groupKey === key);
  if (idx < 0) return;

  const target = cards[idx]!;
  activeGroupKey.value = key;
  const maxScroll = Math.max(0, rail.scrollWidth - rail.clientWidth);
  if (maxScroll <= 0) return;

  const targetLeft =
    rail.clientWidth < target.offsetWidth || cards.length <= 1
      ? target.offsetLeft
      : Math.round((idx / (cards.length - 1)) * maxScroll);
  rail.scrollTo({ left: targetLeft, behavior: "smooth" });
}

watch(activeGroupKey, (key) => {
  if (!key) return;
  void nextTick(() => {
    const strip = pillStripRef.value;
    if (!strip) return;
    const pill = Array.from(strip.querySelectorAll<HTMLElement>("[data-pill-key]")).find(
      (el) => el.dataset.pillKey === key
    );
    pill?.scrollIntoView({ behavior: "smooth", inline: "nearest", block: "nearest" });
  });
});

let railResizeObserver: ResizeObserver | null = null;

onMounted(() => {
  void nextTick(syncRailScrollState);
  if (railRef.value) {
    railResizeObserver = new ResizeObserver(() => {
      syncRailScrollState();
    });
    railResizeObserver.observe(railRef.value);
  }
});

watch(
  groupedCards,
  () => {
    void nextTick(syncRailScrollState);
  },
  { flush: "post" }
);

onBeforeUnmount(() => {
  railResizeObserver?.disconnect();
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-3">
    <div
      class="flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3"
    >
      <div>
        <div class="text-[14px] font-extrabold text-[var(--ink-primary)]">
          低价值废片分流审查（按语义独立归类，保护发票与文档）
        </div>
        <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
          全部废片分类默认不勾选，可逐项确认或点击卡片右上角「全选 / 清空勾选」后安全清理。
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          v-if="selectedItems.length > 0"
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3.5 py-2 text-[12px] font-semibold text-[var(--ink-secondary)] transition hover:bg-[#EFE7D5]"
          @click="clearAllSelections"
        >
          清空勾选
        </button>

        <button
          type="button"
          :disabled="selectedItems.length === 0"
          class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-2 text-[12.5px] font-bold text-[#FAF6EE] transition hover:bg-[var(--accent-red-dark)] disabled:cursor-not-allowed disabled:opacity-45"
          @click="emit('clean', selectedItems, 'utility')"
        >
          安全清理已选 {{ selectedItems.length }} 项（释放 {{ formatBytes(selectedBytes) }}）
        </button>
      </div>
    </div>

    <div
      v-if="groupedCards.length === 0"
      class="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] py-12 text-[var(--ink-muted)]"
    >
      <div class="text-[30px]">🐾</div>
      <div class="text-[14.5px] font-bold text-[var(--ink-primary)]">当前没有检测到可疑废片</div>
      <div class="text-[12px]">开启偏好设置中的「Vision 智能美学与废片分析」可发现更多过期截图与二维码</div>
    </div>

    <template v-else>
      <div class="flex shrink-0 items-center justify-between gap-2">
        <div
          ref="pillStripRef"
          class="utility-pill-strip flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto py-0.5"
        >
          <button
            v-for="group in groupedCards"
            :key="group.key"
            :data-pill-key="group.key"
            type="button"
            class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11.5px] font-semibold transition"
            :class="
              (selectedCountByGroup[group.key] ?? 0) > 0
                ? 'border-[#D9A296] bg-[#F9ECE8] text-[var(--accent-red)]'
                : activeGroupKey === group.key
                  ? 'border-[var(--card-dark)] bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-secondary)] hover:bg-[#F3ECDC]'
            "
            @click="scrollToCard(group.key)"
          >
            <span
              class="h-2 w-2 rounded-full"
              :style="{ backgroundColor: group.badgeColor }"
            ></span>
            <span>{{ group.title }}</span>
            <span class="serif-num opacity-75">
              {{
                (selectedCountByGroup[group.key] ?? 0) > 0
                  ? `${selectedCountByGroup[group.key]}/${group.items.length}`
                  : group.items.length
              }}
            </span>
          </button>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            :disabled="!canScrollLeft"
            class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-primary)] transition hover:bg-[#F3ECDC] disabled:cursor-not-allowed disabled:opacity-35"
            aria-label="向左滚动分类卡片"
            title="向左滚动"
            @click="scrollRailBy(-402)"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
              <path d="M15 18l-6-6 6-6" />
            </svg>
          </button>
          <button
            type="button"
            :disabled="!canScrollRight"
            class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-primary)] transition hover:bg-[#F3ECDC] disabled:cursor-not-allowed disabled:opacity-35"
            aria-label="向右滚动分类卡片"
            title="向右滚动"
            @click="scrollRailBy(402)"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
              <path d="M9 18l6-6-6-6" />
            </svg>
          </button>
        </div>
      </div>

      <div
        ref="railRef"
        class="relative flex min-h-0 flex-1 gap-3.5 overflow-x-auto overflow-y-hidden pb-1.5"
        @scroll.passive="syncRailScrollState"
      >
        <UtilityCategoryCard
          v-for="group in groupedCards"
          :key="group.key"
          :data-group-key="group.key"
          :group="group"
          :selected-ids="selectedIds"
          :selected-count="selectedCountByGroup[group.key] ?? 0"
          @toggle="toggle"
          @select-all="selectAllInGroup(group)"
          @clear-selection="clearGroupSelection(group)"
          @open-lightbox="(idx) => openUtilityLightbox(group, idx)"
        />
      </div>
    </template>
  </div>
</template>

<style scoped>
.utility-pill-strip {
  scrollbar-width: none;
}

.utility-pill-strip::-webkit-scrollbar {
  display: none;
}
</style>
