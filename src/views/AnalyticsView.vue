<script setup lang="ts">
import { computed } from "vue";
import { useCleanupStore } from "@/stores/cleanup";
import { useLibraryStore } from "@/stores/library";
import type { CategoryKey } from "@/types/media";
import { formatBytes } from "@/utils/format";

const library = useLibraryStore();
const cleanup = useCleanupStore();

const reclaimTotalBytes = computed(
  () =>
    library.overview.screenshotsBytes +
    library.overview.recordingsBytes +
    library.overview.duplicatesBytes +
    library.overview.utilityBytes
);

const reclaimBase = computed(() => Math.max(1, reclaimTotalBytes.value));

const maxMonthlyCount = computed(() =>
  Math.max(
    1,
    ...library.overview.insights.peakYearMonthly.map((m) => m.count)
  )
);

function pctOfReclaim(bytes: number): string {
  return `${Math.min(100, (bytes / reclaimBase.value) * 100).toFixed(1)}%`;
}

function monthHeight(count: number): string {
  if (count <= 0) return "4px";
  return `${Math.max(6, Math.round((count / maxMonthlyCount.value) * 60))}px`;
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

    <!-- Row 4: Peak Year Monthly Activity -->
    <section class="flex flex-col gap-3 rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
      <div class="flex items-baseline justify-between">
        <h3 class="text-[15.5px] font-extrabold text-[var(--ink-primary)]">
          {{
            library.overview.insights.peakYear > 0
              ? `${library.overview.insights.peakYear} 年月度拍摄活跃度`
              : "月度拍摄活跃度"
          }}
        </h3>
        <span class="text-[12px] text-[var(--ink-muted)]">
          <template v-if="library.overview.insights.peakYear > 0">
            全年共
            <strong class="text-[var(--ink-primary)]">
              {{ library.overview.insights.peakYearCount }} 项
            </strong>
            · 峰值月份
            <strong class="text-[var(--accent-red)]">
              {{ library.overview.insights.peakMonth }}（{{ library.overview.insights.peakMonthCount }} 项）
            </strong>
          </template>
          <template v-else>导入照片后自动绘制月度活跃曲线</template>
        </span>
      </div>

      <div class="grid h-[84px] grid-cols-12 items-end gap-2 pt-1">
        <div
          v-for="m in library.overview.insights.peakYearMonthly"
          :key="m.month"
          class="flex h-[82px] flex-col items-center justify-end gap-1.5"
          :title="`${m.month}月 · ${m.count} 项`"
        >
          <div class="flex h-[60px] w-full items-end justify-center">
            <div
              class="w-full max-w-[24px] rounded-t-[6px] rounded-b-[3px] transition-all"
              :class="
                m.count === maxMonthlyCount && m.count > 0
                  ? 'bg-[var(--accent-red)]'
                  : m.count >= maxMonthlyCount * 0.45 && m.count > 0
                    ? 'bg-[var(--accent-gold-bar)]'
                    : 'bg-[#DCD3C0]'
              "
              :style="{ height: monthHeight(m.count) }"
            ></div>
          </div>
          <span
            class="text-[10.5px]"
            :class="
              m.count === maxMonthlyCount && m.count > 0
                ? 'font-bold text-[var(--accent-red)]'
                : 'text-[var(--ink-muted)]'
            "
          >
            {{ m.month }}月
          </span>
        </div>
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
