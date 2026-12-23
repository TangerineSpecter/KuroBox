<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import {
  contentTagLabels,
  type CategoryKey,
  type ContentTag,
  type MediaAssetDto,
  type ScoreBucketItem,
  type YearlyMonthlyItem
} from "@/types/media";
import {
  buildDemoSceneSvgDataUri,
  formatBytes,
  formatDateTime,
  formatDuration,
  formatResolution,
  formatTotalDuration
} from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();
const lightbox = useLightboxStore();

const selectedYear = ref<number>(0);
const activityMode = ref<"count" | "size" | "heatmap">("count");
const hoveredHour = ref<number | null>(null);

const availableYearEntries = computed<YearlyMonthlyItem[]>(() => {
  const list = library.overview.insights.monthlyByYear ?? [];
  if (list.length > 0) return list;
  if (library.overview.insights.peakYear > 0) {
    return [
      {
        year: library.overview.insights.peakYear,
        total: library.overview.insights.peakYearCount,
        totalBytes: 0,
        months: library.overview.insights.peakYearMonthly
      }
    ];
  }
  return [];
});

watch(
  availableYearEntries,
  (entries) => {
    if (entries.length === 0) {
      selectedYear.value = 0;
      return;
    }
    if (!entries.some((e) => e.year === selectedYear.value)) {
      // 默认优先展示最新有记录年份，支持用户自由切换历年
      selectedYear.value = entries[0].year;
    }
  },
  { immediate: true }
);

const activeYearEntry = computed<YearlyMonthlyItem | null>(
  () =>
    availableYearEntries.value.find((e) => e.year === selectedYear.value) ??
    availableYearEntries.value[0] ??
    null
);

const activeMonths = computed(
  () => activeYearEntry.value?.months ?? library.overview.insights.peakYearMonthly
);

const reclaimTotalBytes = computed(
  () =>
    library.overview.screenshotsBytes +
    library.overview.recordingsBytes +
    library.overview.duplicatesBytes +
    library.overview.utilityBytes
);

const reclaimBase = computed(() => Math.max(1, reclaimTotalBytes.value));

const reviewedCount = computed(() =>
  Math.max(0, library.overview.totalCount - library.overview.unreviewedTotal)
);

const reviewedPercent = computed(() => {
  if (library.overview.totalCount <= 0) return 0;
  return Math.min(100, Math.round((reviewedCount.value / library.overview.totalCount) * 100));
});

const maxMonthlyValue = computed(() =>
  Math.max(
    1,
    ...activeMonths.value.map((m) =>
      activityMode.value === "size" ? (m.sizeBytes ?? 0) : m.count
    )
  )
);

const scoreDistribution = computed<ScoreBucketItem[]>(
  () => library.overview.insights.scoreDistribution ?? []
);

const maxScoreBucketCount = computed(() =>
  Math.max(1, ...scoreDistribution.value.map((b) => b.count))
);

const activeYearPeakMonth = computed(() => {
  const year = activeYearEntry.value?.year ?? 0;
  let best = { month: 0, count: 0, sizeBytes: 0 };
  for (const m of activeMonths.value) {
    const val = activityMode.value === "size" ? (m.sizeBytes ?? 0) : m.count;
    const bestVal = activityMode.value === "size" ? best.sizeBytes : best.count;
    if (val > bestVal) {
      best = { month: m.month, count: m.count, sizeBytes: m.sizeBytes ?? 0 };
    }
  }
  const label =
    year > 0 && best.month > 0
      ? `${year}.${String(best.month).padStart(2, "0")}`
      : "—";
  return { label, count: best.count, sizeBytes: best.sizeBytes };
});

interface HeatmapCell {
  date: string;
  count: number;
  inYear: boolean;
  level: 0 | 1 | 2 | 3 | 4;
}

const activeHeatmap = computed(() => {
  const year = activeYearEntry.value?.year || new Date().getFullYear();
  const entry = (library.overview.insights.dailyHeatmapByYear ?? []).find(
    (item) => item.year === year
  );
  const countMap = new Map<string, number>();
  let maxDay = 0;
  let activeDays = 0;
  let peakDate = "";
  for (const d of entry?.days ?? []) {
    countMap.set(d.date, d.count);
    if (d.count > 0) activeDays += 1;
    if (d.count > maxDay) {
      maxDay = d.count;
      peakDate = d.date;
    }
  }

  const jan1 = new Date(year, 0, 1);
  const dec31 = new Date(year, 11, 31);
  const startOffset = (jan1.getDay() + 6) % 7; // 周一 = 0
  const gridStart = new Date(year, 0, 1 - startOffset);
  const endOffset = 6 - ((dec31.getDay() + 6) % 7);
  const gridEnd = new Date(year, 11, 31 + endOffset);

  const weeks: HeatmapCell[][] = [];
  const monthLabels: Array<{ weekIndex: number; label: string }> = [];
  let lastLabeledMonth = -1;

  const cursor = new Date(gridStart);
  let weekIdx = 0;
  while (cursor <= gridEnd) {
    const col: HeatmapCell[] = [];
    for (let row = 0; row < 7; row++) {
      const y = cursor.getFullYear();
      const m = cursor.getMonth() + 1;
      const d = cursor.getDate();
      const inYear = y === year;
      const dateStr = `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
      const count = inYear ? (countMap.get(dateStr) ?? 0) : 0;

      if (inYear && d <= 7 && m !== lastLabeledMonth) {
        if (monthLabels.length === 0 || weekIdx - monthLabels[monthLabels.length - 1].weekIndex >= 3) {
          monthLabels.push({ weekIndex: weekIdx, label: `${m}月` });
          lastLabeledMonth = m;
        }
      }

      let level: 0 | 1 | 2 | 3 | 4 = 0;
      if (count > 0 && maxDay > 0) {
        const ratio = count / maxDay;
        if (ratio >= 0.75) level = 4;
        else if (ratio >= 0.45) level = 3;
        else if (ratio >= 0.2) level = 2;
        else level = 1;
      }

      col.push({ date: dateStr, count, inYear, level });
      cursor.setDate(cursor.getDate() + 1);
    }
    weeks.push(col);
    weekIdx += 1;
  }

  return { year, weeks, monthLabels, activeDays, maxDay, peakDate };
});

const topTags = computed(() => library.overview.insights.topTags ?? []);
const maxTagCount = computed(() => Math.max(1, ...topTags.value.map((t) => t.count)));

const orientationTotal = computed(() => {
  const o = library.overview.insights.orientation;
  if (!o) return 0;
  return o.landscapeCount + o.portraitCount + o.squareCount;
});

const orientationPct = computed(() => {
  const total = orientationTotal.value;
  const o = library.overview.insights.orientation;
  if (!total || !o) return { landscape: 0, portrait: 0, square: 0 };
  const landscape = Math.round((o.landscapeCount / total) * 100);
  const portrait = Math.round((o.portraitCount / total) * 100);
  const square = Math.max(0, 100 - landscape - portrait);
  return { landscape, portrait, square };
});

const largestAssets = computed(() => library.overview.insights.largestAssets ?? []);

const hourlyDistribution = computed(() => {
  const raw = library.overview.insights.hourlyDistribution ?? [];
  return Array.from({ length: 24 }, (_, h) => raw[h] ?? 0);
});
const maxHourlyCount = computed(() => Math.max(1, ...hourlyDistribution.value));

const weekdayDistribution = computed(() => {
  const raw = library.overview.insights.weekdayDistribution ?? [];
  const labels = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
  const counts = labels.map((_, idx) => raw[idx] ?? 0);
  const total = counts.reduce((a, b) => a + b, 0);
  return labels.map((label, idx) => ({
    weekday: idx,
    label,
    count: counts[idx],
    pct: total > 0 ? Math.round((counts[idx] / total) * 100) : 0,
    isWeekend: idx >= 5
  }));
});
const maxWeekdayCount = computed(() =>
  Math.max(1, ...weekdayDistribution.value.map((d) => d.count))
);

const shootingPersona = computed(() => {
  const hours = hourlyDistribution.value;
  const totalH = hours.reduce((a, b) => a + b, 0);
  if (totalH === 0) return "";

  let bestHour = 0;
  for (let h = 1; h < 24; h++) {
    if (hours[h] > hours[bestHour]) bestHour = h;
  }

  let timeLabel = "全天记录派";
  if (bestHour >= 5 && bestHour < 9) timeLabel = "清晨微光派";
  else if (bestHour >= 9 && bestHour < 12) timeLabel = "上午晴朗派";
  else if (bestHour >= 12 && bestHour < 16) timeLabel = "午后漫步派";
  else if (bestHour >= 16 && bestHour < 19) timeLabel = "黄金日落派";
  else if (bestHour >= 19 && bestHour < 23) timeLabel = "夜色光影派";
  else timeLabel = "深夜夜猫子";

  const wd = weekdayDistribution.value;
  const weekdayAvg = (wd[0].count + wd[1].count + wd[2].count + wd[3].count + wd[4].count) / 5;
  const weekendAvg = (wd[5].count + wd[6].count) / 2;
  const dayLabel =
    weekendAvg > weekdayAvg * 1.25
      ? "周末更活跃"
      : weekdayAvg > weekendAvg * 1.25
        ? "工作日记录多"
        : "每天都在拍";

  const peakWindowStart = Math.max(0, bestHour - 1);
  const peakWindowEnd = Math.min(23, bestHour + 1);
  const windowCount =
    (hours[peakWindowStart] ?? 0) +
    (hours[bestHour] ?? 0) +
    (peakWindowEnd !== bestHour ? (hours[peakWindowEnd] ?? 0) : 0);
  const windowPct = Math.round((windowCount / totalH) * 100);

  return `${timeLabel} · ${dayLabel}（${String(bestHour).padStart(2, "0")}:00 附近占比约 ${windowPct}%）`;
});

function pctOfReclaim(bytes: number): string {
  return `${Math.min(100, (bytes / reclaimBase.value) * 100).toFixed(1)}%`;
}

function monthHeight(count: number, sizeBytes = 0): string {
  const val = activityMode.value === "size" ? sizeBytes : count;
  if (val <= 0) return "4px";
  return `${Math.max(6, Math.round((val / maxMonthlyValue.value) * 60))}px`;
}

function scoreBarHeight(count: number): string {
  if (count <= 0) return "4px";
  return `${Math.max(8, Math.round((count / maxScoreBucketCount.value) * 64))}px`;
}

function hourBarHeight(count: number): string {
  if (count <= 0) return "4px";
  return `${Math.max(6, Math.round((count / maxHourlyCount.value) * 136))}px`;
}

function weekdayBarWidth(count: number): string {
  if (count <= 0) return "0%";
  return `${Math.max(4, Math.round((count / maxWeekdayCount.value) * 100))}%`;
}

function heatmapCellColor(cell: HeatmapCell): string {
  if (!cell.inYear) return "transparent";
  switch (cell.level) {
    case 4:
      return "var(--accent-red)";
    case 3:
      return "#C87954";
    case 2:
      return "var(--accent-gold-bar)";
    case 1:
      return "#E8D49E";
    default:
      return "#ECE5D4";
  }
}

function tagLabel(tag: string): string {
  return contentTagLabels[tag as ContentTag] ?? tag;
}

function openTagTopic(tag: string, count: number) {
  const label = tagLabel(tag);
  cleanup.openCategoryModal("all", {
    contentTags: [tag as ContentTag],
    title: `「${label}」相关照片`,
    subtitle: `共命中 ${count.toLocaleString()} 项，可直接勾选清理或标记保留`
  });
}

function assetThumbSrc(asset: MediaAssetDto): string {
  if (asset.thumbUrl) return asset.thumbUrl;
  return buildDemoSceneSvgDataUri(asset.demoScene || "sunset", asset.demoTitle || asset.filename);
}

function openLargestAsset(index: number) {
  const list = largestAssets.value;
  if (!list.length) return;
  lightbox.open({
    title: "空间黑洞 Top 5",
    entries: list.map((asset, i) => ({
      asset,
      badgeText: `#${i + 1} · ${formatBytes(asset.fileSize)}`
    })),
    startIndex: index
  });
}

function openScoreBucket(bucket: ScoreBucketItem) {
  if (bucket.count <= 0) return;
  cleanup.openCategoryModal("all", {
    scoreMin: bucket.min,
    scoreMax: bucket.max,
    title: `评分 ${bucket.label} 分的照片`,
    subtitle: `按综合评分从高到低排列（共 ${bucket.count} 项）`
  });
}

function openMonthBucket(month: number, count: number, sizeBytes = 0) {
  const year = activeYearEntry.value?.year;
  if (!year || count <= 0) return;
  const takenStart = Math.floor(new Date(year, month - 1, 1, 0, 0, 0).getTime() / 1000);
  const takenEnd = Math.floor(new Date(year, month, 1, 0, 0, 0).getTime() / 1000);
  const bySize = activityMode.value === "size";
  cleanup.openCategoryModal("all", {
    takenStart,
    takenEnd,
    sortBy: bySize ? "size_desc" : "date_desc",
    title: `${year} 年 ${month} 月的照片`,
    subtitle: bySize
      ? `按文件体积从大到小排列（共 ${count.toLocaleString()} 项 · ${formatBytes(sizeBytes)}）`
      : `按拍摄时间从新到旧排列（共 ${count.toLocaleString()} 项）`
  });
}

function openHeatmapDay(cell: HeatmapCell) {
  if (!cell.inYear || cell.count <= 0) return;
  const [y, m, d] = cell.date.split("-").map(Number);
  if (!y || !m || !d) return;
  const takenStart = Math.floor(new Date(y, m - 1, d, 0, 0, 0).getTime() / 1000);
  const takenEnd = Math.floor(new Date(y, m - 1, d + 1, 0, 0, 0).getTime() / 1000);
  cleanup.openCategoryModal("all", {
    takenStart,
    takenEnd,
    sortBy: "date_desc",
    title: `${y} 年 ${m} 月 ${d} 日的照片`,
    subtitle: `当日共记录 ${cell.count.toLocaleString()} 项媒体`
  });
}

function openHourBucket(hour: number, count: number) {
  if (count <= 0) return;
  const hh = String(hour).padStart(2, "0");
  cleanup.openCategoryModal("all", {
    takenHour: hour,
    sortBy: "date_desc",
    title: `${hh}:00 — ${hh}:59 拍摄的照片`,
    subtitle: `按拍摄时间从新到旧排列（共 ${count.toLocaleString()} 项）`
  });
}

function openWeekdayBucket(weekday: number, label: string, count: number) {
  if (count <= 0) return;
  cleanup.openCategoryModal("all", {
    takenWeekday: weekday,
    sortBy: "date_desc",
    title: `${label}拍摄的照片`,
    subtitle: `按拍摄时间从新到旧排列（共 ${count.toLocaleString()} 项）`
  });
}

function openCat(cat: CategoryKey) {
  cleanup.openCategoryModal(cat);
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <!-- Hero Dark Storage Card -->
    <section
      class="rounded-[20px] bg-[var(--card-dark)] px-6 py-5 text-[var(--ink-on-dark)] shadow-[0_6px_18px_rgba(28,27,23,0.12)]"
    >
      <div class="flex items-center justify-between text-[12.5px]">
        <span class="text-[var(--ink-on-dark-muted)]">
          照片与视频共占用
          <template v-if="library.overview.cloudBytes > 0">
            （本地 {{ formatBytes(library.overview.localBytes) }} · iCloud 云端
            {{ formatBytes(library.overview.cloudBytes) }}）
          </template>
          <template v-if="library.overview.freedTotalBytes > 0">
            · 累计已安全释放 {{ formatBytes(library.overview.freedTotalBytes) }}
          </template>
        </span>
        <span class="text-[13px] font-semibold text-[var(--ink-on-dark)]">
          {{ library.overview.totalCount }} 项
        </span>
      </div>

      <div class="serif-num mt-1.5 mb-4 text-[42px] leading-[1.1] text-[var(--ink-on-dark)]">
        {{ formatBytes(library.overview.totalBytes) }}
      </div>

      <div class="mb-4 flex h-[10px] w-full overflow-hidden rounded-full bg-[#33302A]">
        <div
          class="h-full bg-[var(--accent-gold-bar)] transition-all duration-400"
          :style="{ width: `${library.photoPercent}%` }"
        ></div>
        <div
          class="h-full bg-[var(--accent-red)] transition-all duration-400"
          :style="{ width: `${library.videoPercent}%` }"
        ></div>
      </div>

      <div class="grid max-w-[480px] grid-cols-2 gap-4">
        <div class="flex flex-col gap-0.5">
          <div class="flex items-center gap-2 text-[12.5px] font-medium text-[#F2EDE2]">
            <span class="h-2 w-2 rounded-full bg-[var(--accent-gold-bar)]"></span>
            <span>照片 · {{ formatBytes(library.overview.photosBytes) }}</span>
          </div>
          <div class="pl-4 text-[11.5px] text-[var(--ink-on-dark-muted)]">
            {{ library.overview.photosCount }} 项
          </div>
        </div>
        <div class="flex flex-col gap-0.5">
          <div class="flex items-center gap-2 text-[12.5px] font-medium text-[#F2EDE2]">
            <span class="h-2 w-2 rounded-full bg-[var(--accent-red)]"></span>
            <span>视频 · {{ formatBytes(library.overview.videosBytes) }}</span>
          </div>
          <div class="pl-4 text-[11.5px] text-[var(--ink-on-dark-muted)]">
            {{ library.overview.videosCount }} 项
          </div>
        </div>
      </div>

      <!-- 整理进度、历史战绩与视频总时长 -->
      <div class="mt-4 grid grid-cols-1 gap-3 border-t border-white/10 pt-3.5 sm:grid-cols-3">
        <div>
          <div class="flex items-center justify-between text-[11.5px]">
            <span class="text-[var(--ink-on-dark-muted)]">整理完成度</span>
            <span class="serif-num font-bold text-[var(--ink-on-dark)]">{{ reviewedPercent }}%</span>
          </div>
          <div class="mt-1.5 h-[5px] overflow-hidden rounded-full bg-[#33302A]">
            <div
              class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
              :style="{ width: `${reviewedPercent}%` }"
            ></div>
          </div>
          <div class="mt-1 text-[11px] tabular-nums text-[var(--ink-on-dark-muted)]">
            已整理 {{ reviewedCount.toLocaleString() }} / {{ library.overview.totalCount.toLocaleString() }} 项
          </div>
        </div>

        <div class="sm:border-l sm:border-white/10 sm:pl-4">
          <div class="text-[11.5px] text-[var(--ink-on-dark-muted)]">累计清理战绩</div>
          <div class="serif-num mt-0.5 text-[16px] font-bold text-[var(--accent-gold)]">
            已释放 {{ formatBytes(library.overview.freedTotalBytes) }}
          </div>
          <div class="mt-0.5 text-[11px] tabular-nums text-[var(--ink-on-dark-muted)]">
            共安全清理 {{ (library.overview.insights.cleanedCount ?? 0).toLocaleString() }} 项
          </div>
        </div>

        <div class="sm:border-l sm:border-white/10 sm:pl-4">
          <div class="text-[11.5px] text-[var(--ink-on-dark-muted)]">视频累计总时长</div>
          <div class="serif-num mt-0.5 text-[16px] font-bold text-[var(--ink-on-dark)]">
            {{ formatTotalDuration(library.overview.insights.videoTotalDurationSecs ?? 0) }}
          </div>
          <div class="mt-0.5 text-[11px] tabular-nums text-[var(--ink-on-dark-muted)]">
            共 {{ library.overview.videosCount.toLocaleString() }} 段视频
            <template v-if="(library.overview.insights.favoriteCount ?? 0) > 0">
              · 收藏 {{ library.overview.insights.favoriteCount }} 项
            </template>
          </div>
        </div>
      </div>
    </section>

    <!-- Row 2: Insights + Usage Ranking -->
    <div class="grid grid-cols-2 items-stretch gap-3.5">
      <div class="flex flex-col gap-2.5">
        <h2 class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">照片库小发现</h2>
        <div class="flex-1 overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]">
          <div class="grid grid-cols-2">
            <div class="border-r border-b border-[var(--divider-light)] px-4 py-3.5">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">记录跨度</div>
              <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
                <template v-if="library.overview.totalCount > 0">
                  <span class="serif-num mr-0.5">{{ library.overview.insights.spanYears }}</span>年
                  <span class="serif-num mr-0.5 ml-1">{{ library.overview.insights.spanMonths }}</span>个月
                </template>
                <template v-else>—</template>
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.spanRange }}
              </div>
            </div>
            <div class="border-b border-[var(--divider-light)] px-4 py-3.5">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一年</div>
              <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
                <template v-if="library.overview.insights.peakYear > 0">
                  <span class="serif-num mr-0.5">{{ library.overview.insights.peakYear }}</span>年
                </template>
                <template v-else>—</template>
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakYearCount }} 项记录
              </div>
            </div>
            <div class="border-r border-b border-[var(--divider-light)] px-4 py-3.5">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的月份</div>
              <div class="serif-num text-[18px] text-[var(--ink-primary)]">
                {{ library.overview.insights.peakMonth }}
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakMonthCount }} 项记录
              </div>
            </div>
            <div class="border-b border-[var(--divider-light)] px-4 py-3.5">
              <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一天</div>
              <div class="serif-num text-[18px] text-[var(--ink-primary)]">
                {{ library.overview.insights.peakDay }}
              </div>
              <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">
                {{ library.overview.insights.peakDayCount }} 项记录
              </div>
            </div>
          </div>
          <div class="flex items-center justify-between px-4 py-3 text-[12.5px] text-[var(--ink-muted)]">
            <span>平均每月</span>
            <span>
              <strong class="serif-num text-[13.5px] text-[var(--ink-primary)]">
                {{ library.overview.insights.avgPerMonth }} 项
              </strong>
              · 按 {{ library.overview.insights.activeMonths }} 个有记录月份
            </span>
          </div>
        </div>
      </div>

      <div class="flex flex-col gap-2.5">
        <div class="flex items-baseline justify-between">
          <h2 class="text-[16.5px] font-extrabold text-[var(--ink-primary)]">占用空间最多</h2>
          <button
            type="button"
            class="cursor-pointer rounded-md px-1.5 py-0.5 text-[12.5px] text-[var(--ink-muted)] hover:bg-black/5 hover:text-[var(--ink-primary)]"
            @click="library.toggleSortBy"
          >
            {{ library.sortBy === "size" ? "按占用排序" : "按数量排序" }}
          </button>
        </div>

        <div class="flex flex-1 flex-col overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]">
          <button
            v-for="item in library.sortedUsageItems"
            :key="item.id"
            type="button"
            class="flex flex-1 cursor-pointer items-center justify-between border-b border-[var(--divider-light)] px-4 py-3 text-left transition last:border-b-0 hover:bg-[#F7F2E6]"
            @click="openCat(item.id as CategoryKey)"
          >
            <div>
              <div class="text-[15px] font-bold text-[var(--ink-primary)]">{{ item.title }}</div>
              <div class="mt-0.5 text-[12px] text-[var(--ink-muted)]">
                {{ item.count === 0 ? item.desc : `${item.count} 项 · ${item.desc}` }}
              </div>
            </div>
            <div class="inline-flex items-center gap-1.5 text-[14.5px] font-bold text-[var(--ink-primary)]">
              <span class="serif-num">
                {{ item.count === 0 ? "0 项" : formatBytes(item.sizeBytes) }}
              </span>
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
                <path d="M9 6l6 6-6 6" />
              </svg>
            </div>
          </button>
        </div>
      </div>
    </div>

    <!-- Row 3: Reclaimable Space + Format Breakdown -->
    <div class="grid grid-cols-2 gap-3.5">
      <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="flex items-baseline justify-between gap-2">
          <div>
            <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">可释放空间评估</h3>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">综合重复项、截图、录屏与废片估算</p>
          </div>
          <div class="serif-num text-[26px] leading-tight text-[var(--accent-red)]">
            {{ formatBytes(reclaimTotalBytes) }}
          </div>
        </div>

        <div class="flex flex-col gap-2.5">
          <div class="flex flex-col gap-1">
            <div class="flex justify-between text-[12px] text-[var(--ink-secondary)]">
              <span>系统截图</span>
              <strong class="serif-num text-[var(--ink-primary)]">
                {{ formatBytes(library.overview.screenshotsBytes) }}
              </strong>
            </div>
            <div class="h-[7px] overflow-hidden rounded-full bg-[#EAE2D3]">
              <div
                class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all"
                :style="{ width: pctOfReclaim(library.overview.screenshotsBytes) }"
              ></div>
            </div>
          </div>

          <div class="flex flex-col gap-1">
            <div class="flex justify-between text-[12px] text-[var(--ink-secondary)]">
              <span>屏幕录制</span>
              <strong class="serif-num text-[var(--ink-primary)]">
                {{ formatBytes(library.overview.recordingsBytes) }}
              </strong>
            </div>
            <div class="h-[7px] overflow-hidden rounded-full bg-[#EAE2D3]">
              <div
                class="h-full rounded-full bg-[var(--accent-blue)] transition-all"
                :style="{ width: pctOfReclaim(library.overview.recordingsBytes) }"
              ></div>
            </div>
          </div>

          <div class="flex flex-col gap-1">
            <div class="flex justify-between text-[12px] text-[var(--ink-secondary)]">
              <span>完全重复与废片</span>
              <strong class="serif-num text-[var(--ink-primary)]">
                {{
                  formatBytes(
                    library.overview.duplicatesBytes + library.overview.utilityBytes
                  )
                }}
              </strong>
            </div>
            <div class="h-[7px] overflow-hidden rounded-full bg-[#EAE2D3]">
              <div
                class="h-full rounded-full bg-[var(--accent-red)] transition-all"
                :style="{
                  width: pctOfReclaim(
                    library.overview.duplicatesBytes + library.overview.utilityBytes
                  )
                }"
              ></div>
            </div>
          </div>
        </div>

        <div class="mt-auto flex flex-wrap gap-2 pt-1">
          <button type="button" class="ana-pill-btn" @click="openCat('screenshots')">清理截图 ›</button>
          <button type="button" class="ana-pill-btn" @click="library.setActiveView('smartclean')">
            去重与废片审查 ›
          </button>
          <button type="button" class="ana-pill-btn" @click="openCat('recordings')">清理录屏 ›</button>
        </div>
      </section>

      <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="flex items-baseline justify-between">
          <div>
            <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">文件格式与体积构成</h3>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">按编码格式分析空间占用原因</p>
          </div>
          <span class="text-[11.5px] text-[var(--ink-muted)]">
            {{ library.overview.formatBreakdown.length }} 类主要格式
          </span>
        </div>

        <div class="flex flex-col gap-2.5">
          <div
            v-for="(fmt, idx) in library.overview.formatBreakdown"
            :key="fmt.id"
            class="flex flex-col gap-1"
          >
            <div class="flex justify-between text-[12px] text-[var(--ink-secondary)]">
              <span>{{ fmt.label }}（{{ fmt.count }} 项）</span>
              <strong class="serif-num text-[var(--ink-primary)]">
                {{ formatBytes(fmt.sizeBytes) }} · {{ Math.round(fmt.percent) }}%
              </strong>
            </div>
            <div class="h-[7px] overflow-hidden rounded-full bg-[#EAE2D3]">
              <div
                class="h-full rounded-full transition-all"
                :style="{
                  width: `${Math.min(100, Math.round(fmt.percent))}%`,
                  background:
                    idx === 0
                      ? 'var(--accent-red)'
                      : idx === 1
                        ? 'var(--accent-gold-bar)'
                        : idx === 2
                          ? 'var(--accent-blue)'
                          : '#8C8577'
                }"
              ></div>
            </div>
          </div>
        </div>

        <div class="mt-auto pt-1 text-[11.5px] text-[var(--ink-muted)]">
          建议优先清理大体积视频、完全重复项与过期截图，可快速释放冗余空间。
        </div>
      </section>
    </div>

    <!-- Row 4: Monthly Activity & Yearly Heatmap (Switchable by Year) -->
    <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex flex-wrap items-center justify-between gap-2.5">
        <div class="flex flex-wrap items-center gap-2.5">
          <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
            {{
              activeYearEntry
                ? `${activeYearEntry.year} 年拍摄活跃度`
                : "年度拍摄活跃度"
            }}
          </h3>

          <div
            v-if="availableYearEntries.length > 1"
            class="flex flex-wrap items-center gap-1 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5"
            role="tablist"
            aria-label="切换年份"
          >
            <button
              v-for="entry in availableYearEntries"
              :key="entry.year"
              type="button"
              role="tab"
              :aria-selected="entry.year === activeYearEntry?.year"
              class="inline-flex shrink-0 whitespace-nowrap cursor-pointer items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold tabular-nums transition"
              :class="
                entry.year === activeYearEntry?.year
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              :title="
                entry.year === library.overview.insights.peakYear
                  ? `${entry.year} 年（历史拍摄最多，共 ${entry.total} 项）`
                  : `${entry.year} 年（共 ${entry.total} 项）`
              "
              @click="selectedYear = entry.year"
            >
              <span>{{ entry.year }}</span>
              <span
                v-if="entry.year === library.overview.insights.peakYear"
                class="h-1.5 w-1.5 rounded-full bg-[var(--accent-red)]"
                aria-hidden="true"
              ></span>
            </button>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2.5">
          <span class="shrink-0 text-[12px] text-[var(--ink-muted)]">
            <template v-if="activityMode === 'heatmap' && activeYearEntry">
              活跃
              <strong class="serif-num text-[var(--ink-primary)]">{{ activeHeatmap.activeDays }} 天</strong>
              <template v-if="activeHeatmap.maxDay > 0">
                · 单日峰值
                <strong class="serif-num text-[var(--accent-red)]">
                  {{ activeHeatmap.peakDate }}（{{ activeHeatmap.maxDay }} 项）
                </strong>
              </template>
            </template>
            <template v-else-if="activeYearEntry">
              全年共
              <strong class="serif-num text-[var(--ink-primary)]">
                {{
                  activityMode === "size"
                    ? formatBytes(activeYearEntry.totalBytes ?? 0)
                    : `${activeYearEntry.total} 项`
                }}
              </strong>
              <template v-if="activeYearPeakMonth.count > 0">
                · 当年峰值
                <strong class="serif-num text-[var(--accent-red)]">
                  {{ activeYearPeakMonth.label }}（{{
                    activityMode === "size"
                      ? formatBytes(activeYearPeakMonth.sizeBytes)
                      : `${activeYearPeakMonth.count} 项`
                  }}）
                </strong>
              </template>
            </template>
            <template v-else>导入照片后自动绘制活跃曲线</template>
          </span>

          <div
            class="inline-flex shrink-0 rounded-full border border-[var(--card-border)] bg-[#F4EFE2] p-0.5"
            role="tablist"
            aria-label="视图切换"
          >
            <button
              type="button"
              class="cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition"
              :class="
                activityMode === 'count'
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              @click="activityMode = 'count'"
            >
              按张数
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition"
              :class="
                activityMode === 'size'
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              @click="activityMode = 'size'"
            >
              按体积
            </button>
            <button
              type="button"
              class="cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition"
              :class="
                activityMode === 'heatmap'
                  ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
                  : 'text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
              "
              @click="activityMode = 'heatmap'"
            >
              年度热力图
            </button>
          </div>
        </div>
      </div>

      <!-- 年度 365 天日历热力图 -->
      <div v-if="activityMode === 'heatmap'" class="flex flex-col gap-2 pt-1">
        <div class="overflow-x-auto pb-1">
          <div class="inline-flex min-w-full flex-col gap-1">
            <!-- 月份标注 -->
            <div class="relative ml-5 h-[14px] text-[10px] text-[var(--ink-muted)]">
              <span
                v-for="ml in activeHeatmap.monthLabels"
                :key="ml.weekIndex"
                class="absolute top-0 whitespace-nowrap"
                :style="{ left: `${ml.weekIndex * 13}px` }"
              >
                {{ ml.label }}
              </span>
            </div>

            <div class="flex items-start gap-1.5">
              <!-- 星期轴 -->
              <div class="grid w-4 shrink-0 grid-rows-7 gap-[3px] text-[9.5px] leading-[10px] text-[var(--ink-muted)]">
                <span>一</span>
                <span></span>
                <span>三</span>
                <span></span>
                <span>五</span>
                <span></span>
                <span>日</span>
              </div>

              <!-- 53 周方格 -->
              <div class="flex gap-[3px]">
                <div
                  v-for="(week, wIdx) in activeHeatmap.weeks"
                  :key="wIdx"
                  class="grid grid-rows-7 gap-[3px]"
                >
                  <button
                    v-for="cell in week"
                    :key="cell.date"
                    type="button"
                    :disabled="!cell.inYear || cell.count === 0"
                    class="h-[10px] w-[10px] rounded-[2px] border-0 p-0 transition-transform"
                    :class="
                      cell.inYear && cell.count > 0
                        ? 'cursor-pointer hover:scale-125 hover:ring-1 hover:ring-[var(--card-dark)]'
                        : 'cursor-default'
                    "
                    :style="{ backgroundColor: heatmapCellColor(cell) }"
                    :title="cell.inYear ? `${cell.date} · ${cell.count} 项${cell.count > 0 ? '（点击查看当天照片）' : ''}` : ''"
                    :aria-label="cell.inYear ? `${cell.date} 共 ${cell.count} 项` : undefined"
                    @click="openHeatmapDay(cell)"
                  ></button>
                </div>
              </div>
            </div>
          </div>
        </div>

        <div class="flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
          <span>悬停查看当日记录数，点击有记录的方格可查看当天照片</span>
          <div class="flex items-center gap-1">
            <span>少</span>
            <span class="h-[10px] w-[10px] rounded-[2px] bg-[#ECE5D4]"></span>
            <span class="h-[10px] w-[10px] rounded-[2px] bg-[#E8D49E]"></span>
            <span class="h-[10px] w-[10px] rounded-[2px] bg-[var(--accent-gold-bar)]"></span>
            <span class="h-[10px] w-[10px] rounded-[2px] bg-[#C87954]"></span>
            <span class="h-[10px] w-[10px] rounded-[2px] bg-[var(--accent-red)]"></span>
            <span>多</span>
          </div>
        </div>
      </div>

      <!-- 月度柱状图（按张数 / 按体积，点击可查看当月照片） -->
      <div v-else class="flex flex-col gap-1.5 pt-1">
        <div class="grid grid-cols-12 items-end gap-1.5">
          <button
            v-for="m in activeMonths"
            :key="m.month"
            type="button"
            :disabled="m.count === 0"
            class="group flex flex-col items-center justify-end gap-1.5 rounded-[10px] px-1 py-1.5 transition"
            :class="
              m.count > 0
                ? 'cursor-pointer hover:bg-[#F4EFE2]'
                : 'cursor-default opacity-60'
            "
            :title="`${activeYearEntry ? `${activeYearEntry.year}.` : ''}${String(m.month).padStart(2, '0')} · ${m.count} 项${(m.sizeBytes ?? 0) > 0 ? ` · ${formatBytes(m.sizeBytes ?? 0)}` : ''}${m.count > 0 ? '（点击查看当月照片）' : ''}`"
            @click="openMonthBucket(m.month, m.count, m.sizeBytes ?? 0)"
          >
            <span class="serif-num shrink-0 max-w-full truncate text-[10px] leading-tight text-[var(--ink-secondary)]">
              {{
                activityMode === "size"
                  ? m.count > 0
                    ? formatBytes(m.sizeBytes ?? 0)
                    : "0"
                  : m.count
              }}
            </span>
            <div class="flex h-[60px] w-full shrink-0 items-end justify-center">
              <div
                class="w-full max-w-[24px] rounded-t-[6px] rounded-b-[3px] transition-all group-hover:opacity-90"
                :class="
                  m.count === 0
                    ? 'bg-[#E5DEC9]'
                    : (activityMode === 'size' ? (m.sizeBytes ?? 0) : m.count) === maxMonthlyValue
                      ? 'bg-[var(--accent-red)]'
                      : (activityMode === 'size' ? (m.sizeBytes ?? 0) : m.count) >= maxMonthlyValue * 0.45
                        ? 'bg-[var(--accent-gold-bar)]'
                        : 'bg-[#C4BBA6]'
                "
                :style="{ height: monthHeight(m.count, m.sizeBytes ?? 0) }"
              ></div>
            </div>
            <span
              class="shrink-0 text-[10.5px] leading-tight"
              :class="
                (activityMode === 'size' ? (m.sizeBytes ?? 0) : m.count) === maxMonthlyValue &&
                m.count > 0
                  ? 'font-bold text-[var(--accent-red)]'
                  : 'text-[var(--ink-muted)]'
              "
            >
              {{ m.month }}月
            </span>
          </button>
        </div>
        <div class="text-right text-[11px] text-[var(--ink-muted)]">
          点击任意月份柱状图可查看并整理当月照片
        </div>
      </div>
    </section>

    <!-- Row 5: Content Topics + Orientation/Device & Space Hogs Top 5 -->
    <div class="grid grid-cols-1 gap-3.5 lg:grid-cols-2">
      <!-- 你最爱拍什么 + 构图与设备 -->
      <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="flex items-baseline justify-between gap-2">
          <div>
            <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">你最爱拍什么</h3>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
              基于本地 AI 内容标签统计，点击任意主题可直接筛选整理
            </p>
          </div>
          <button
            v-if="topTags.length > 0"
            type="button"
            class="cursor-pointer rounded-md px-1.5 py-0.5 text-[11.5px] font-semibold text-[var(--accent-blue)] hover:bg-black/5"
            @click="library.setActiveView('graph')"
          >
            语义图谱 ›
          </button>
        </div>

        <div v-if="topTags.length > 0" class="flex flex-col gap-2">
          <button
            v-for="(item, idx) in topTags"
            :key="item.tag"
            type="button"
            class="group flex cursor-pointer flex-col gap-1 rounded-[10px] px-2 py-1 text-left transition hover:bg-[#F7F2E6]"
            @click="openTagTopic(item.tag, item.count)"
          >
            <div class="flex items-center justify-between text-[12px]">
              <span class="flex items-center gap-1.5 font-semibold text-[var(--ink-primary)]">
                <span class="serif-num w-4 text-[11px] text-[var(--ink-muted)]">{{ idx + 1 }}</span>
                <span>{{ tagLabel(item.tag) }}</span>
              </span>
              <span class="text-[11.5px] text-[var(--ink-secondary)]">
                <strong class="serif-num text-[var(--ink-primary)]">{{ item.count.toLocaleString() }}</strong> 项 ·
                {{ formatBytes(item.sizeBytes) }}
              </span>
            </div>
            <div class="h-[6px] overflow-hidden rounded-full bg-[#EAE2D3]">
              <div
                class="h-full rounded-full transition-all"
                :style="{
                  width: `${Math.max(4, Math.round((item.count / maxTagCount) * 100))}%`,
                  background:
                    idx === 0
                      ? 'var(--accent-red)'
                      : idx <= 2
                        ? 'var(--accent-gold-bar)'
                        : 'var(--accent-blue)'
                }"
              ></div>
            </div>
          </button>
        </div>

        <div
          v-else
          class="flex flex-1 items-center justify-center rounded-[12px] border border-dashed border-[var(--card-border)] bg-[#FAF6EC] px-4 py-6 text-center text-[12px] text-[var(--ink-muted)]"
        >
          开启「智能分析照片」或「增强内容分类」后，这里会自动展示你最常拍摄的内容主题。
        </div>

        <!-- 构图比例底栏 -->
        <div class="mt-auto flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2.5 text-[11.5px]">
          <span class="font-semibold text-[var(--ink-secondary)]">构图比例</span>
          <span v-if="orientationTotal > 0" class="tabular-nums text-[var(--ink-primary)]">
            横图 {{ orientationPct.landscape }}% · 竖图 {{ orientationPct.portrait }}% · 方形 {{ orientationPct.square }}%
          </span>
          <span v-else class="text-[var(--ink-muted)]">暂无尺寸数据</span>
        </div>
      </section>

      <!-- 空间黑洞 Top 5 -->
      <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
        <div class="flex items-baseline justify-between gap-2">
          <div>
            <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">空间黑洞 Top 5</h3>
            <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
              当前图库体积最大的 5 个文件，点击可直接预览或定位清理
            </p>
          </div>
          <button
            type="button"
            class="cursor-pointer rounded-md px-1.5 py-0.5 text-[11.5px] font-semibold text-[var(--accent-red)] hover:bg-black/5"
            @click="openCat('largevideos')"
          >
            大视频整理 ›
          </button>
        </div>

        <div v-if="largestAssets.length > 0" class="flex flex-1 flex-col divide-y divide-[var(--divider-light)]">
          <button
            v-for="(asset, idx) in largestAssets"
            :key="asset.id"
            type="button"
            class="flex cursor-pointer items-center gap-3 rounded-[10px] px-1.5 py-2.5 text-left transition hover:bg-[#F7F2E6]"
            @click="openLargestAsset(idx)"
          >
            <span
              class="serif-num flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-bold"
              :class="
                idx === 0
                  ? 'bg-[var(--accent-red)] text-[#FAF6EE]'
                  : 'bg-[#EAE2D3] text-[var(--ink-secondary)]'
              "
            >
              {{ idx + 1 }}
            </span>

            <div class="relative h-[44px] w-[44px] shrink-0 overflow-hidden rounded-[9px] border border-[var(--card-border)] bg-[#EAE3D2]">
              <img
                :src="assetThumbSrc(asset)"
                :alt="asset.filename"
                class="h-full w-full object-cover"
                loading="lazy"
              />
              <span
                v-if="asset.mediaType === 'video' && formatDuration(asset.duration)"
                class="absolute right-0.5 bottom-0.5 rounded bg-black/70 px-1 text-[9px] font-semibold text-white tabular-nums"
              >
                {{ formatDuration(asset.duration) }}
              </span>
            </div>

            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-bold text-[var(--ink-primary)]">
                {{ asset.filename }}
              </div>
              <div class="mt-0.5 truncate text-[11px] text-[var(--ink-muted)]">
                {{ formatResolution(asset.width, asset.height) || (asset.mediaType === "video" ? "视频" : "照片") }}
                · {{ formatDateTime(asset.takenAt) }}
              </div>
            </div>

            <div class="shrink-0 text-right">
              <div class="serif-num text-[14px] font-bold text-[var(--accent-red)]">
                {{ formatBytes(asset.fileSize) }}
              </div>
              <div class="text-[10.5px] text-[var(--ink-muted)]">
                {{ asset.isCloudOnly ? "iCloud" : "本地" }}
              </div>
            </div>
          </button>
        </div>

        <div
          v-else
          class="flex flex-1 items-center justify-center rounded-[12px] border border-dashed border-[var(--card-border)] bg-[#FAF6EC] px-4 py-6 text-center text-[12px] text-[var(--ink-muted)]"
        >
          导入照片或视频后，会自动列出占用空间最大的文件。
        </div>
      </section>
    </div>

    <!-- Row 6: Shooting Habits (24h Rhythm & Weekday Distribution) -->
    <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">拍摄习惯画像</h3>
          <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            统计全库拍摄时段与星期偏好，点击任意时段或星期可筛选查看对应照片
          </p>
        </div>
        <span
          v-if="shootingPersona"
          class="rounded-full border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--accent-red)]"
        >
          {{ shootingPersona }}
        </span>
      </div>

      <div class="grid grid-cols-1 gap-5 lg:grid-cols-12">
        <!-- 24 小时节律 -->
        <div class="flex flex-col gap-2 lg:col-span-7">
          <div class="flex items-center justify-between text-[11.5px] font-semibold text-[var(--ink-secondary)]">
            <span>24 小时拍摄时段分布</span>
            <span
              v-if="hoveredHour !== null"
              class="font-semibold tabular-nums text-[var(--accent-red)]"
            >
              {{ String(hoveredHour).padStart(2, "0") }}:00 - {{ String(hoveredHour).padStart(2, "0") }}:59 ·
              {{ (hourlyDistribution[hoveredHour] ?? 0).toLocaleString() }} 项
            </span>
            <span v-else class="font-normal text-[var(--ink-muted)]">00:00 — 23:00</span>
          </div>
          <div class="grid grid-cols-[repeat(24,minmax(0,1fr))] items-end gap-0.5 pt-1">
            <button
              v-for="(cnt, hour) in hourlyDistribution"
              :key="hour"
              type="button"
              :disabled="cnt === 0"
              class="group flex h-[144px] flex-col items-center justify-end rounded-[6px] px-[1px] py-1 transition"
              :class="
                cnt > 0
                  ? 'cursor-pointer hover:bg-[#F4EFE2]'
                  : 'cursor-default opacity-60'
              "
              :title="`${String(hour).padStart(2, '0')}:00 - ${String(hour).padStart(2, '0')}:59 · ${cnt.toLocaleString()} 项${cnt > 0 ? '（点击筛选此时段照片）' : ''}`"
              @mouseenter="hoveredHour = hour"
              @mouseleave="hoveredHour = null"
              @focus="hoveredHour = hour"
              @blur="hoveredHour = null"
              @click="openHourBucket(hour, cnt)"
            >
              <div class="flex h-[136px] w-full shrink-0 items-end">
                <div
                  class="w-full rounded-t-[4px] rounded-b-[2px] transition-all group-hover:opacity-90"
                  :class="
                    cnt === maxHourlyCount && cnt > 0
                      ? 'bg-[var(--accent-red)]'
                      : cnt >= maxHourlyCount * 0.55 && cnt > 0
                        ? 'bg-[var(--accent-gold-bar)]'
                        : 'bg-[#DCD3C0]'
                  "
                  :style="{ height: hourBarHeight(cnt) }"
                ></div>
              </div>
            </button>
          </div>
          <div class="flex justify-between text-[10.5px] tabular-nums text-[var(--ink-muted)]">
            <span>00:00 深夜</span>
            <span>06:00 清晨</span>
            <span>12:00 正午</span>
            <span>18:00 日落</span>
            <span>23:00</span>
          </div>
        </div>

        <!-- 周一至周日分布（横向进度条列表，可点击筛选） -->
        <div class="flex flex-col gap-2 border-t border-[var(--divider-light)] pt-3 lg:col-span-5 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-5">
          <div class="flex items-center justify-between text-[11.5px] font-semibold text-[var(--ink-secondary)]">
            <span>星期活跃分布</span>
            <span class="font-normal text-[var(--ink-muted)]">按拍摄占比 · 点击筛选</span>
          </div>
          <div class="flex flex-1 flex-col justify-between gap-1">
            <button
              v-for="wd in weekdayDistribution"
              :key="wd.weekday"
              type="button"
              :disabled="wd.count === 0"
              class="group flex items-center gap-2.5 rounded-[8px] px-2 py-1 text-left transition"
              :class="
                wd.count > 0
                  ? 'cursor-pointer hover:bg-[#F4EFE2]'
                  : 'cursor-default opacity-60'
              "
              :title="`${wd.label} · ${wd.count.toLocaleString()} 项（占 ${wd.pct}%）${wd.count > 0 ? ' · 点击查看当天拍摄的照片' : ''}`"
              @click="openWeekdayBucket(wd.weekday, wd.label, wd.count)"
            >
              <span
                class="w-7 shrink-0 text-[11.5px] leading-tight"
                :class="
                  wd.count === maxWeekdayCount && wd.count > 0
                    ? 'font-bold text-[var(--accent-red)]'
                    : wd.isWeekend
                      ? 'font-semibold text-[var(--ink-primary)]'
                      : 'text-[var(--ink-secondary)]'
                "
              >
                {{ wd.label }}
              </span>
              <div class="h-[7px] flex-1 overflow-hidden rounded-full bg-[#EAE2D3]">
                <div
                  class="h-full rounded-full transition-all group-hover:opacity-90"
                  :class="
                    wd.count === maxWeekdayCount && wd.count > 0
                      ? 'bg-[var(--accent-red)]'
                      : wd.isWeekend && wd.count > 0
                        ? 'bg-[var(--accent-gold-bar)]'
                        : 'bg-[#C4BBA6]'
                  "
                  :style="{ width: weekdayBarWidth(wd.count) }"
                ></div>
              </div>
              <span class="serif-num flex shrink-0 items-baseline gap-1.5 text-right text-[11px] leading-tight tabular-nums">
                <span class="text-[var(--ink-primary)]">{{ wd.count.toLocaleString() }}</span>
                <span class="w-7 text-[10.5px] font-normal text-[var(--ink-muted)]">{{ wd.pct }}%</span>
              </span>
            </button>
          </div>
        </div>
      </div>
    </section>

    <!-- Row 5: Photo Quality & Apple Vision Score Distribution (0~100) -->
    <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex flex-wrap items-center justify-between gap-2.5">
        <div>
          <div class="flex items-center gap-2">
            <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
              照片评分分布（0 ~ 100 分）
            </h3>
            <span
              v-if="library.overview.insights.visionScoredCount > 0"
              class="rounded-full bg-[#EEF3F7] px-2 py-0.5 text-[10.5px] font-bold text-[var(--accent-blue)]"
            >
              智能评分 · {{ library.overview.insights.visionScoredCount }} 张
            </span>
          </div>
          <p class="mt-0.5 text-[11.5px] text-[var(--ink-muted)]">
            <template v-if="library.overview.insights.totalScoredCount > 0">
              已评 {{ library.overview.insights.totalScoredCount }} 张照片 · 平均
              <strong class="serif-num text-[var(--ink-primary)]">
                {{ library.overview.insights.avgScore.toFixed(1) }} 分
              </strong>
              · 点击任意分数区间柱状图按分值从高到低查看
            </template>
            <template v-else>
              点击右侧按钮即可对照片库进行本地智能美学评分
            </template>
          </p>
        </div>

        <button
          type="button"
          :disabled="library.scanProgress.isRunning || library.overview.photosCount === 0"
          class="shrink-0 whitespace-nowrap cursor-pointer rounded-full border border-[var(--card-border)] bg-[var(--card-dark)] px-3.5 py-1.5 text-[11.5px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45"
          @click="library.startVisionScoring"
        >
          {{
            library.scanProgress.isRunning
              ? "评分分析进行中…"
              : library.overview.insights.visionScoredCount >= library.overview.photosCount &&
                  library.overview.photosCount > 0
                ? "已完成全部评分"
                : "运行智能评分"
          }}
        </button>
      </div>

      <div class="grid grid-cols-10 items-end gap-2 pt-1">
        <button
          v-for="bucket in scoreDistribution"
          :key="bucket.label"
          type="button"
          :disabled="bucket.count === 0"
          class="group flex flex-col items-center justify-end gap-1.5 rounded-[10px] px-1 py-1.5 transition"
          :class="
            bucket.count > 0
              ? 'cursor-pointer hover:bg-[#F4EFE2]'
              : 'cursor-default opacity-60'
          "
          :title="`${bucket.label} 分 · ${bucket.count} 张${bucket.count > 0 ? '（点击从高到低查看）' : ''}`"
          @click="openScoreBucket(bucket)"
        >
          <span class="serif-num shrink-0 max-w-full truncate text-[10px] leading-tight text-[var(--ink-secondary)]">
            {{ bucket.count }}
          </span>
          <div class="flex h-[64px] w-full shrink-0 items-end justify-center">
            <div
              class="w-full max-w-[26px] rounded-t-[6px] rounded-b-[3px] transition-all group-hover:opacity-90"
              :class="
                bucket.count === 0
                  ? 'bg-[#E5DEC9]'
                  : bucket.min >= 70
                    ? 'bg-[var(--accent-red)]'
                    : bucket.min >= 40
                      ? 'bg-[var(--accent-gold-bar)]'
                      : 'bg-[#C4BBA6]'
              "
              :style="{ height: scoreBarHeight(bucket.count) }"
            ></div>
          </div>
          <span class="serif-num shrink-0 text-[10px] leading-tight text-[var(--ink-muted)]">
            {{ bucket.label }}
          </span>
        </button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.ana-pill-btn {
  border: 1px solid var(--card-border);
  background: #FAF6EC;
  color: var(--ink-primary);
  border-radius: 999px;
  padding: 5px 12px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  transition: all 0.15s ease;
}

.ana-pill-btn:hover {
  background: var(--card-dark);
  border-color: var(--card-dark);
  color: var(--ink-on-dark);
}
</style>
