<script setup lang="ts">
import { computed, ref, watch } from "vue";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";

const props = defineProps<{
  items: MediaAssetDto[];
}>();

const emit = defineEmits<{
  clean: [targets: MediaAssetDto[], category: string];
}>();

const library = useLibraryStore();
const lightbox = useLightboxStore();

interface UtilityCardGroup {
  key: string;
  title: string;
  desc: string;
  defaultChecked: boolean;
  badgeColor: string;
  items: MediaAssetDto[];
}

const BUCKET_META: Array<Omit<UtilityCardGroup, "items">> = [
  {
    key: "expired_voucher",
    title: "过期凭证与临时截图",
    desc: "OCR 命中取件码 / 取餐号 / 验证码且超过 30 天",
    defaultChecked: true,
    badgeColor: "#A95140"
  },
  {
    key: "qrcode",
    title: "二维码与临时备忘",
    desc: "大占比条码或核销码 · 无人脸 · 超过 14 天",
    defaultChecked: true,
    badgeColor: "#3C5D7A"
  },
  {
    key: "blurry",
    title: "口袋误拍与严重模糊",
    desc: "仅检测实拍照片：严重失焦、模糊或过曝/死黑（已排除截图与动图）",
    defaultChecked: true,
    badgeColor: "#785C24"
  },
  {
    key: "document",
    title: "文档、白板与小票",
    desc: "防误删保护：仅归类展示，绝不默认勾选",
    defaultChecked: false,
    badgeColor: "#4A463E"
  },
  {
    key: "short_video",
    title: "误触短视频",
    desc: "时长 ≤ 2 秒的偶发误触视频",
    defaultChecked: false,
    badgeColor: "#3C5D7A"
  },
  {
    key: "meme",
    title: "低清表情包与梗图",
    desc: "长边小于 600px 且无相机 EXIF",
    defaultChecked: false,
    badgeColor: "#8C6B4F"
  }
];

const selectedIds = ref<Set<number>>(new Set());

watch(
  () => props.items,
  (list) => {
    const next = new Set<number>();
    for (const item of list) {
      const cat = item.utilityCategory || "document";
      // 文档、小票、短视频默认不勾选（架构方案 5.3 节红线）
      if (cat === "expired_voucher" || cat === "qrcode" || cat === "blurry") {
        next.add(item.id);
      }
    }
    selectedIds.value = next;
  },
  { immediate: true }
);

const groupedCards = computed<UtilityCardGroup[]>(() => {
  return BUCKET_META.map((meta) => ({
    ...meta,
    items: props.items.filter(
      (i) => (i.utilityCategory || "document") === meta.key
    )
  })).filter((g) => g.items.length > 0);
});

const selectedItems = computed(() =>
  props.items.filter((i) => selectedIds.value.has(i.id))
);

const selectedBytes = computed(() =>
  selectedItems.value.reduce((acc, i) => acc + i.fileSize, 0)
);

function toggle(id: number) {
  const next = new Set(selectedIds.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selectedIds.value = next;
}

function groupSelectedCount(group: UtilityCardGroup): number {
  let count = 0;
  for (const item of group.items) {
    if (selectedIds.value.has(item.id)) count += 1;
  }
  return count;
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
</script>

<template>
  <div class="flex flex-col gap-3.5">
    <div
      class="flex flex-wrap items-center justify-between gap-3 rounded-[16px] border border-[var(--card-border)] bg-[var(--card-light)] px-4 py-3"
    >
      <div>
        <div class="text-[14px] font-extrabold text-[var(--ink-primary)]">
          低价值废片分流审查（按语义独立归类，保护发票与文档）
        </div>
        <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
          过期取件码与严重模糊项默认勾选；报销单、文档与小票仅归类展示，需人工确认。
        </div>
      </div>

      <button
        type="button"
        :disabled="selectedItems.length === 0"
        class="cursor-pointer rounded-full bg-[var(--accent-red)] px-4 py-2 text-[12.5px] font-bold text-[#FAF6EE] transition hover:bg-[var(--accent-red-dark)] disabled:cursor-not-allowed disabled:opacity-45"
        @click="emit('clean', selectedItems, 'utility')"
      >
        安全清理已选 {{ selectedItems.length }} 项（释放 {{ formatBytes(selectedBytes) }}）
      </button>
    </div>

    <div
      v-if="groupedCards.length === 0"
      class="flex flex-col items-center justify-center gap-2 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] py-12 text-[var(--ink-muted)]"
    >
      <div class="text-[30px]">🐾</div>
      <div class="text-[14.5px] font-bold text-[var(--ink-primary)]">当前没有检测到可疑废片</div>
      <div class="text-[12px]">开启偏好设置中的「Vision 智能美学与废片分析」可发现更多过期截图与二维码</div>
    </div>

    <div v-else class="grid grid-cols-1 items-start gap-3.5 lg:grid-cols-2">
      <section
        v-for="group in groupedCards"
        :key="group.key"
        class="flex flex-col gap-2.5 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4"
      >
        <div class="flex items-start justify-between gap-2">
          <div>
            <div class="flex items-center gap-2">
              <span
                class="h-2.5 w-2.5 rounded-full"
                :style="{ backgroundColor: group.badgeColor }"
              ></span>
              <h3 class="text-[14.5px] font-extrabold text-[var(--ink-primary)]">
                {{ group.title }}
              </h3>
              <span class="serif-num rounded-full bg-black/[0.06] px-2 py-0.5 text-[11px] font-bold text-[var(--ink-secondary)]">
                {{ group.items.length }}
              </span>
            </div>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">{{ group.desc }}</p>
          </div>
          <span
            v-if="!group.defaultChecked"
            class="shrink-0 rounded-full border border-[#D8CEB8] bg-[#FAF6EC] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ink-secondary)]"
          >
            默认不勾选
          </span>
        </div>

        <div class="flex max-h-[396px] flex-col gap-2 overflow-y-auto pr-1">
          <div
            v-for="(item, idx) in group.items"
            :key="item.id"
            class="flex cursor-pointer items-center gap-3 rounded-[13px] border p-2.5 transition"
            :class="
              selectedIds.has(item.id)
                ? 'border-[#D9A296] bg-[#F9ECE8]'
                : 'border-[var(--card-border)] bg-[#FAF6EC] hover:bg-[#F3ECDC]'
            "
            @click="toggle(item.id)"
          >
            <button
              type="button"
              class="group relative h-[46px] w-[56px] shrink-0 cursor-zoom-in overflow-hidden rounded-[9px] bg-[#23211C]"
              aria-label="放大查看此图"
              title="放大查看原比例大图（← → 切换同组废片）"
              @click.stop="openUtilityLightbox(group, idx)"
            >
              <ThumbImage
                :src="item.thumbUrl"
                :alt="item.filename"
                img-class="object-cover"
                compact
              />
              <span
                class="absolute inset-0 flex items-center justify-center bg-black/40 text-white opacity-0 transition group-hover:opacity-100"
              >
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
                  <circle cx="11" cy="11" r="7" />
                  <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
                </svg>
              </span>
            </button>
            <div class="min-w-0 flex-1">
              <div class="truncate text-[12.5px] font-bold text-[var(--ink-primary)]">
                {{ item.filename }}
              </div>
              <div class="truncate text-[11px] text-[var(--ink-muted)]">
                {{ item.utilityReason || "规则命中" }} · {{ formatBytes(item.fileSize) }}
              </div>
              <div class="mt-0.5 flex items-center gap-2">
                <span
                  v-if="item.ocrSummary"
                  class="truncate text-[10.5px] font-medium text-[var(--accent-blue)]"
                >
                  OCR：{{ item.ocrSummary }}
                </span>
                <button
                  v-if="item.sourceType === 'local'"
                  type="button"
                  class="shrink-0 cursor-pointer text-[10.5px] font-semibold text-[var(--accent-blue)] hover:underline"
                  @click.stop="library.revealAssetInFinder(item)"
                >
                  访达定位
                </button>
              </div>
            </div>
            <span
              class="shrink-0 rounded-full px-2.5 py-1 text-[11px] font-bold"
              :class="
                selectedIds.has(item.id)
                  ? 'bg-[var(--accent-red)] text-white'
                  : 'border border-[var(--card-border)] bg-[var(--card-light)] text-[var(--ink-secondary)]'
              "
            >
              {{ selectedIds.has(item.id) ? "待删" : "保留" }}
            </span>
          </div>
        </div>

        <div
          v-if="group.items.length > 5"
          class="flex items-center justify-between border-t border-[var(--card-border)]/70 pt-2 text-[11px] text-[var(--ink-muted)]"
        >
          <span>共 {{ group.items.length }} 项 · 已选 {{ groupSelectedCount(group) }} 项</span>
          <span>列表内可上下滚动查看全部</span>
        </div>
      </section>
    </div>
  </div>
</template>
