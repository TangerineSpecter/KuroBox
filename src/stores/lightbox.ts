import { defineStore } from "pinia";
import { computed, ref } from "vue";
import type { MediaAssetDto } from "@/types/media";

export interface LightboxEntry {
  asset: MediaAssetDto;
  badgeText?: string;
  reasonTags?: string[];
}

export interface LightboxOpenOptions {
  title?: string;
  entries: LightboxEntry[];
  startIndex: number;
  isSelected?: (assetId: number) => boolean;
  onToggleSelect?: (assetId: number) => void;
}

export const useLightboxStore = defineStore("lightbox", () => {
  const isOpen = ref(false);
  const title = ref("");
  const entries = ref<LightboxEntry[]>([]);
  const currentIndex = ref(0);
  const isSelectedFn = ref<((assetId: number) => boolean) | null>(null);
  const onToggleSelectFn = ref<((assetId: number) => void) | null>(null);

  const currentEntry = computed<LightboxEntry | null>(() => {
    if (!isOpen.value || entries.value.length === 0) return null;
    return entries.value[currentIndex.value] ?? null;
  });

  const hasPrev = computed(() => currentIndex.value > 0);
  const hasNext = computed(() => currentIndex.value < entries.value.length - 1);
  const canToggleSelect = computed(() => onToggleSelectFn.value !== null);

  const isCurrentSelected = computed(() => {
    const entry = currentEntry.value;
    if (!entry || !isSelectedFn.value) return false;
    return isSelectedFn.value(entry.asset.id);
  });

  function isAssetSelected(assetId: number): boolean {
    return isSelectedFn.value ? isSelectedFn.value(assetId) : false;
  }

  function open(options: LightboxOpenOptions) {
    if (options.entries.length === 0) return;
    const clamped = Math.max(
      0,
      Math.min(options.startIndex, options.entries.length - 1)
    );
    title.value = options.title ?? "";
    entries.value = options.entries;
    currentIndex.value = clamped;
    isSelectedFn.value = options.isSelected ?? null;
    onToggleSelectFn.value = options.onToggleSelect ?? null;
    isOpen.value = true;
  }

  function close() {
    isOpen.value = false;
    entries.value = [];
    title.value = "";
    currentIndex.value = 0;
    isSelectedFn.value = null;
    onToggleSelectFn.value = null;
  }

  function prev() {
    if (currentIndex.value > 0) {
      currentIndex.value -= 1;
    }
  }

  function next() {
    if (currentIndex.value < entries.value.length - 1) {
      currentIndex.value += 1;
    }
  }

  function jumpTo(index: number) {
    if (index >= 0 && index < entries.value.length) {
      currentIndex.value = index;
    }
  }

  function toggleCurrentSelect() {
    const entry = currentEntry.value;
    if (!entry || !onToggleSelectFn.value) return;
    onToggleSelectFn.value(entry.asset.id);
  }

  return {
    isOpen,
    title,
    entries,
    currentIndex,
    currentEntry,
    hasPrev,
    hasNext,
    canToggleSelect,
    isCurrentSelected,
    isAssetSelected,
    open,
    close,
    prev,
    next,
    jumpTo,
    toggleCurrentSelect
  };
});
