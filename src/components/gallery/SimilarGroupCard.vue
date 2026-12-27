<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { computeDefaultGroupSelection } from "@/utils/stateInvariants";
import ThumbImage from "@/components/gallery/ThumbImage.vue";
import { useLibraryStore } from "@/stores/library";
import { useLightboxStore } from "@/stores/lightbox";
import { useSettingsStore } from "@/stores/settings";
const settingsStore = useSettingsStore();
import type { AssetGroupDto, MediaAssetDto } from "@/types/media";
import { formatBytes, formatResolution, groupTypeLabel, toHdThumbUrl } from "@/utils/format";

const props = defineProps<{
  group: AssetGroupDto;
}>();

const emit = defineEmits<{
  clean: [targets: MediaAssetDto[], groupType: string];
}>();

const library = useLibraryStore();
const lightbox = useLightboxStore();

const selectedIds = ref<Set<number>>(
  computeDefaultGroupSelection(
    props.group.members.map((m) => ({ assetId: m.asset.id, isRecommended: m.isRecommended }))
  )
);

watch(
  () => props.group.members,
  (members) => {
    selectedIds.value = computeDefaultGroupSelection(
      members.map((m) => ({ assetId: m.asset.id, isRecommended: m.isRecommended }))
    );
  }
);

const selectedTargets = computed(() =>
  props.group.members
    .filter((m) => selectedIds.value.has(m.asset.id))
    .map((m) => m.asset)
);

const selectedBytes = computed(() =>
  selectedTargets.value.reduce((acc, a) => acc + a.fileSize, 0)
);

function toggleMember(assetId: number) {
  const next = new Set(selectedIds.value);
  if (next.has(assetId)) {
    next.delete(assetId);
  } else {
    next.add(assetId);
  }
  selectedIds.value = next;
}

function selectRecommendedKeep() {
  selectedIds.value = new Set(
    props.group.members.filter((m) => !m.isRecommended).map((m) => m.asset.id)
  );
}

function openMemberLightbox(index: number) {
  lightbox.open({
    title: groupTypeLabel(props.group.groupType),
    entries: props.group.members.map((m) => ({
      asset: m.asset,
      badgeText: m.isRecommended
        ? `★ 推荐保留 · ${m.bestScore.toFixed(0)}分`
        : `综合 ${m.bestScore.toFixed(0)}分`,
      reasonTags: m.reasonTags
    })),
    startIndex: index,
    isSelected: (assetId) => selectedIds.value.has(assetId),
    onToggleSelect: toggleMember
  });
}
</script>

<template>
  <article class="rounded-[18px] border border-[var(--card-border)] bg-[var(--card-light)] p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <span
          class="rounded-full px-2.5 py-0.5 text-[11.5px] font-bold"
          :class="
            group.groupType === 'exact' || group.groupType === 'cloud_dup'
              ? 'bg-[#F8ECE8] text-[var(--accent-red)]'
              : 'bg-[#F3E9D2] text-[#785C24]'
          "
        >
          {{ groupTypeLabel(group.groupType) }}
        </span>
        <span class="text-[13px] font-bold text-[var(--ink-primary)]">
          共 {{ group.members.length }} 张候选 · 建议释放
          <strong class="serif-num text-[var(--accent-red)]">
            {{ formatBytes(group.reclaimableBytes) }}
          </strong>
        </span>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          class="cursor-pointer rounded-full border border-[var(--card-border)] bg-[#FAF6EC] px-3 py-1 text-[11.5px] font-semibold text-[var(--ink-secondary)] transition hover:bg-[#EFE8D8]"
          @click="selectRecommendedKeep"
        >
          仅保留推荐最佳
        </button>
        <button
          type="button"
          :disabled="selectedTargets.length === 0"
          class="cursor-pointer rounded-full bg-[var(--card-dark)] px-3.5 py-1 text-[11.5px] font-bold text-[var(--ink-on-dark)] transition hover:bg-[var(--accent-red)] disabled:cursor-not-allowed disabled:opacity-45"
          @click="emit('clean', selectedTargets, group.groupType)"
        >
          清理选中 {{ selectedTargets.length }} 张（{{ formatBytes(selectedBytes) }}）
        </button>
      </div>
    </div>

    <div class="grid grid-cols-2 gap-3 lg:grid-cols-3">
      <div
        v-for="(member, idx) in group.members"
        :key="member.asset.id"
        class="group relative flex cursor-pointer flex-col overflow-hidden rounded-[14px] border transition"
        :class="
          selectedIds.has(member.asset.id)
            ? 'border-[var(--accent-red)] bg-[#F9ECE8]'
            : member.isRecommended
              ? 'border-[#C8AC64] bg-[#FCF7EA]'
              : 'border-[var(--card-border)] bg-[#FAF6EC]'
        "
        @click="toggleMember(member.asset.id)"
      >
        <div class="relative h-[138px] w-full overflow-hidden bg-[#23211C]">
          <ThumbImage
            :src="toHdThumbUrl(member.asset.thumbUrl)"
            :alt="member.asset.filename"
            img-class="object-cover"
          />

          <span
            v-if="member.isRecommended"
            class="absolute top-2 left-2 rounded-full bg-[var(--card-dark)]/90 px-2.5 py-0.5 text-[11px] font-bold text-[var(--accent-gold)]"
          >
            ★ 推荐保留 · {{ member.bestScore.toFixed(0) }}分
          </span>
          <span
            v-else
            class="absolute top-2 left-2 rounded-full bg-black/55 px-2 py-0.5 text-[10.5px] font-semibold text-[#FAF6EE]"
          >
            综合 {{ member.bestScore.toFixed(0) }}分
          </span>

          <span
            class="absolute top-2 right-2 rounded-full px-2.5 py-0.5 text-[11px] font-bold"
            :class="
              selectedIds.has(member.asset.id)
                ? 'bg-[var(--accent-red)] text-white'
                : 'bg-[#FCF9F2]/90 text-[var(--ink-primary)]'
            "
          >
            {{ selectedIds.has(member.asset.id) ? `待移${settingsStore.trashName}` : "保留" }}
          </span>

          <button
            type="button"
            class="absolute right-2 bottom-2 inline-flex cursor-pointer items-center gap-1 rounded-full bg-black/62 px-2 py-1 text-[10.5px] font-semibold text-[#FAF6EE] backdrop-blur-[2px] transition hover:bg-black/85"
            aria-label="放大查看此图"
            title="放大查看原比例大图（← → 可切换同组候选）"
            @click.stop="openMemberLightbox(idx)"
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">
              <circle cx="11" cy="11" r="7" />
              <path d="M21 21l-4.35-4.35M11 8v6M8 11h6" />
            </svg>
            <span>放大</span>
          </button>
        </div>

        <div class="flex flex-col gap-1.5 p-2.5">
          <div class="flex items-center justify-between gap-2">
            <span class="truncate text-[12.5px] font-bold text-[var(--ink-primary)]">
              {{ member.asset.filename }}
            </span>
            <span class="serif-num shrink-0 text-[11.5px] text-[var(--ink-muted)]">
              {{ formatBytes(member.asset.fileSize) }}
            </span>
          </div>

          <div class="flex items-center justify-between gap-2 text-[10.5px] text-[var(--ink-muted)]">
            <span class="truncate">
              {{ formatResolution(member.asset.width, member.asset.height) || member.asset.formatExt.toUpperCase() }}
            </span>
            <button
              v-if="member.asset.sourceType === 'local'"
              type="button"
              class="shrink-0 cursor-pointer font-semibold text-[var(--accent-blue)] hover:underline"
              @click.stop="library.revealAssetInFinder(member.asset)"
            >
              {{ settingsStore.fileManagerName }}定位
            </button>
          </div>

          <div class="flex flex-wrap gap-1">
            <span
              v-for="tag in member.reasonTags"
              :key="tag"
              class="rounded-md bg-black/[0.06] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink-secondary)]"
            >
              {{ tag }}
            </span>
            <span
              v-if="member.asset.isCloudOnly"
              class="rounded-md bg-[#3C5D7A]/15 px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--accent-blue)]"
            >
              仅云端（0下载）
            </span>
          </div>
        </div>
      </div>
    </div>
  </article>
</template>
