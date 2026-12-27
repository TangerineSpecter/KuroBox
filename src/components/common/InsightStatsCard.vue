<script setup lang="ts">
import { useLibraryStore } from "@/stores/library";
const library = useLibraryStore();
defineProps<{ dense?: boolean }>();
</script>

<template>
  <div class="overflow-hidden rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)]" :class="{ 'flex-1': !dense }">
    <div class="grid grid-cols-2">
      <div class="border-r border-b border-[var(--divider-light)] px-4" :class="dense ? 'py-3' : 'py-3.5'">
        <div class="mb-1 text-[12px] text-[var(--ink-muted)]">记录跨度</div>
        <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
          <template v-if="library.overview.totalCount > 0">
            <span class="serif-num mr-0.5">{{ library.overview.insights.spanYears }}</span>年
            <span class="serif-num mr-0.5 ml-1">{{ library.overview.insights.spanMonths }}</span>个月
          </template>
          <template v-else>—</template>
        </div>
        <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">{{ library.overview.insights.spanRange }}</div>
      </div>
      <div class="border-b border-[var(--divider-light)] px-4" :class="dense ? 'py-3' : 'py-3.5'">
        <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一年</div>
        <div class="text-[18px] font-bold tracking-[-0.01em] text-[var(--ink-primary)]">
          <template v-if="library.overview.insights.peakYear > 0">
            <span class="serif-num mr-0.5">{{ library.overview.insights.peakYear }}</span>年
          </template>
          <template v-else>—</template>
        </div>
        <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">{{ library.overview.insights.peakYearCount }} 项记录</div>
      </div>
      <div class="border-r border-b border-[var(--divider-light)] px-4" :class="dense ? 'py-3' : 'py-3.5'">
        <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的月份</div>
        <div class="serif-num text-[18px] text-[var(--ink-primary)]">{{ library.overview.insights.peakMonth }}</div>
        <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">{{ library.overview.insights.peakMonthCount }} 项记录</div>
      </div>
      <div class="border-b border-[var(--divider-light)] px-4" :class="dense ? 'py-3' : 'py-3.5'">
        <div class="mb-1 text-[12px] text-[var(--ink-muted)]">拍得最多的一天</div>
        <div class="serif-num text-[18px] text-[var(--ink-primary)]">{{ library.overview.insights.peakDay }}</div>
        <div class="mt-1 text-[11.5px] tabular-nums text-[#9A9385]">{{ library.overview.insights.peakDayCount }} 项记录</div>
      </div>
    </div>
    <div class="flex items-center justify-between px-4 text-[12.5px] text-[var(--ink-muted)]" :class="dense ? 'py-2.5' : 'py-3'">
      <span>平均每月</span>
      <span>
        <strong class="serif-num text-[13.5px] text-[var(--ink-primary)]">{{ library.overview.insights.avgPerMonth }} 项</strong>
        · 按 {{ library.overview.insights.activeMonths }} 个有记录月份
      </span>
    </div>
  </div>
</template>
