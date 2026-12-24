<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";

export interface KuroSelectOption<T extends string | number = string | number> {
  value: T;
  label: string;
  triggerLabel?: string;
  description?: string;
  badge?: string | number;
  disabled?: boolean;
}

defineOptions({
  inheritAttrs: false
});

const props = withDefaults(
  defineProps<{
    modelValue: string | number | null;
    options: KuroSelectOption[];
    prefix?: string;
    placeholder?: string;
    variant?: "pill" | "compact" | "ghost";
    size?: "sm" | "md";
    align?: "left" | "right";
    menuMinWidth?: number;
    title?: string;
    ariaLabel?: string;
    disabled?: boolean;
  }>(),
  {
    prefix: undefined,
    placeholder: "请选择",
    variant: "pill",
    size: "sm",
    align: "left",
    menuMinWidth: 152,
    title: undefined,
    ariaLabel: undefined,
    disabled: false
  }
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string | number): void;
  (e: "change", value: string | number): void;
}>();

const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLDivElement | null>(null);
const open = ref(false);
const activeIndex = ref(-1);
const menuStyle = ref<Record<string, string>>({});

const selectedOption = computed(() =>
  props.options.find((opt) => opt.value === props.modelValue) ?? null
);

const displayLabel = computed(() => {
  if (!selectedOption.value) return props.placeholder;
  return selectedOption.value.triggerLabel ?? selectedOption.value.label;
});

const triggerClasses = computed(() => {
  const base =
    "inline-flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap select-none transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--card-dark)] disabled:cursor-default disabled:opacity-45";

  if (props.variant === "ghost") {
    return [
      base,
      "rounded-lg border border-transparent bg-transparent px-1.5 py-0.5 text-[11px] font-medium hover:bg-[#EFE8D8] hover:text-[var(--ink-primary)]",
      open.value ? "bg-[#EFE8D8] text-[var(--ink-primary)]" : "text-[var(--ink-muted)]"
    ];
  }

  if (props.variant === "compact") {
    return [
      base,
      props.size === "md" ? "px-3 py-1.5 text-[12.5px]" : "px-2.5 py-1 text-[12px]",
      "rounded-[10px] border font-bold text-[var(--ink-primary)]",
      open.value
        ? "border-[var(--card-dark)] bg-[#FFFDF8]"
        : "border-[var(--card-border)] bg-[#FAF6EC] hover:border-[#CFC3AA] hover:bg-[#EFE8D8]"
    ];
  }

  return [
    base,
    props.size === "md" ? "px-3 py-1 text-[12px]" : "px-2.5 py-0.5 text-[11.5px]",
    "rounded-full border font-semibold text-[var(--ink-primary)]",
    open.value
      ? "border-[var(--card-dark)] bg-[#FFFDF8]"
      : "border-[var(--card-border)] bg-[#FAF6EC] hover:border-[#CFC3AA] hover:bg-[#EFE8D8]"
  ];
});

function findEnabledIndex(start: number, step: 1 | -1): number {
  const len = props.options.length;
  if (len === 0) return -1;
  let idx = start;
  for (let i = 0; i < len; i++) {
    if (idx < 0) idx = len - 1;
    if (idx >= len) idx = 0;
    if (!props.options[idx].disabled) return idx;
    idx += step;
  }
  return -1;
}

function updateMenuPosition() {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const margin = 12;
  const gap = 6;
  const hasDesc = props.options.some((o) => Boolean(o.description));
  const estItemHeight = hasDesc ? 50 : 34;
  const estMenuHeight = Math.min(280, props.options.length * estItemHeight + 14);
  const spaceBelow = window.innerHeight - rect.bottom - margin;
  const spaceAbove = rect.top - margin;
  const openUp = spaceBelow < estMenuHeight && spaceAbove > spaceBelow;

  const naturalWidth = Math.max(rect.width, props.menuMinWidth);
  const maxAllowedWidth = Math.max(120, window.innerWidth - margin * 2);
  const width = Math.min(naturalWidth, maxAllowedWidth);

  let left = props.align === "right" ? rect.right - width : rect.left;
  left = Math.max(margin, Math.min(left, window.innerWidth - width - margin));

  const style: Record<string, string> = {
    left: `${Math.round(left)}px`,
    minWidth: `${Math.round(width)}px`,
    maxWidth: `${Math.round(maxAllowedWidth)}px`
  };

  if (openUp) {
    style.bottom = `${Math.round(window.innerHeight - rect.top + gap)}px`;
    style.maxHeight = `${Math.max(120, Math.min(280, spaceAbove - gap))}px`;
  } else {
    style.top = `${Math.round(rect.bottom + gap)}px`;
    style.maxHeight = `${Math.max(120, Math.min(280, spaceBelow - gap))}px`;
  }

  menuStyle.value = style;
}

function handlePointerDown(e: PointerEvent) {
  const target = e.target as Node | null;
  if (!target) return;
  if (triggerRef.value?.contains(target) || menuRef.value?.contains(target)) {
    return;
  }
  close(false);
}

function handleWindowResize() {
  updateMenuPosition();
}

function handleScroll(e: Event) {
  const target = e.target as Node | null;
  if (target && menuRef.value?.contains(target)) return;
  close(false);
}

function handleKeyDown(e: KeyboardEvent) {
  if (!open.value) return;

  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    close(true);
    return;
  }
  if (e.key === "ArrowDown") {
    e.preventDefault();
    e.stopPropagation();
    activeIndex.value = findEnabledIndex(activeIndex.value + 1, 1);
    scrollActiveOptionIntoView();
    return;
  }
  if (e.key === "ArrowUp") {
    e.preventDefault();
    e.stopPropagation();
    activeIndex.value = findEnabledIndex(
      activeIndex.value < 0 ? props.options.length - 1 : activeIndex.value - 1,
      -1
    );
    scrollActiveOptionIntoView();
    return;
  }
  if (e.key === "Home") {
    e.preventDefault();
    e.stopPropagation();
    activeIndex.value = findEnabledIndex(0, 1);
    scrollActiveOptionIntoView();
    return;
  }
  if (e.key === "End") {
    e.preventDefault();
    e.stopPropagation();
    activeIndex.value = findEnabledIndex(props.options.length - 1, -1);
    scrollActiveOptionIntoView();
    return;
  }
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    e.stopPropagation();
    const opt = props.options[activeIndex.value];
    if (opt && !opt.disabled) {
      selectOption(opt, true);
    }
    return;
  }
  if (e.key === "Tab") {
    close(false);
  }
}

function scrollActiveOptionIntoView() {
  void nextTick(() => {
    const el = menuRef.value?.querySelector<HTMLElement>(
      `[data-option-index="${activeIndex.value}"]`
    );
    el?.scrollIntoView({ block: "nearest" });
  });
}

function attachListeners() {
  window.addEventListener("pointerdown", handlePointerDown, true);
  window.addEventListener("keydown", handleKeyDown, true);
  window.addEventListener("resize", handleWindowResize);
  window.addEventListener("scroll", handleScroll, true);
}

function detachListeners() {
  window.removeEventListener("pointerdown", handlePointerDown, true);
  window.removeEventListener("keydown", handleKeyDown, true);
  window.removeEventListener("resize", handleWindowResize);
  window.removeEventListener("scroll", handleScroll, true);
}

function openMenu() {
  if (props.disabled || props.options.length === 0) return;
  if (activeClose && activeClose !== closeSelf) {
    activeClose();
  }
  activeClose = closeSelf;
  open.value = true;

  const currentIdx = props.options.findIndex(
    (opt) => opt.value === props.modelValue && !opt.disabled
  );
  activeIndex.value = currentIdx >= 0 ? currentIdx : findEnabledIndex(0, 1);

  updateMenuPosition();
  attachListeners();
  scrollActiveOptionIntoView();
}

function close(restoreFocus: boolean) {
  if (!open.value) return;
  open.value = false;
  activeIndex.value = -1;
  detachListeners();
  if (activeClose === closeSelf) {
    activeClose = null;
  }
  if (restoreFocus) {
    triggerRef.value?.focus();
  }
}

function closeSelf() {
  close(false);
}

function toggleMenu() {
  if (open.value) {
    close(false);
  } else {
    openMenu();
  }
}

function selectOption(opt: KuroSelectOption, fromKeyboard = false) {
  if (opt.disabled) return;
  close(fromKeyboard);
  if (!fromKeyboard) {
    triggerRef.value?.blur();
  }
  emit("update:modelValue", opt.value);
  emit("change", opt.value);
}

onBeforeUnmount(() => {
  detachListeners();
  if (activeClose === closeSelf) {
    activeClose = null;
  }
});
</script>

<script lang="ts">
// 全局同时只保留一个展开的 KuroSelect 下拉面板
let activeClose: (() => void) | null = null;
</script>

<template>
  <button
    ref="triggerRef"
    type="button"
    :disabled="disabled"
    :title="title"
    :aria-label="ariaLabel"
    :aria-expanded="open"
    aria-haspopup="listbox"
    :class="triggerClasses"
    @click="toggleMenu"
  >
    <span v-if="prefix" class="text-[var(--ink-muted)] font-medium">{{ prefix }}：</span>
    <span>{{ displayLabel }}</span>
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2.2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class="shrink-0 opacity-65 transition-transform duration-150"
      :class="open ? 'rotate-180 opacity-95' : ''"
    >
      <path d="M6 9l6 6 6-6" />
    </svg>
  </button>

  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-120 ease-out"
      enter-from-class="opacity-0 scale-95"
      enter-to-class="opacity-100 scale-100"
      leave-active-class="transition duration-90 ease-in"
      leave-from-class="opacity-100 scale-100"
      leave-to-class="opacity-0 scale-95"
    >
      <div
        v-if="open"
        ref="menuRef"
        role="listbox"
        class="fixed z-[80] overflow-y-auto rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] p-1.5 shadow-[0_12px_30px_rgba(28,27,23,0.14),0_2px_6px_rgba(28,27,23,0.06)]"
        :style="menuStyle"
      >
        <button
          v-for="(opt, idx) in options"
          :key="String(opt.value)"
          :data-option-index="idx"
          type="button"
          role="option"
          :aria-selected="opt.value === modelValue"
          :disabled="opt.disabled"
          class="flex w-full cursor-pointer items-center justify-between gap-2.5 rounded-[9px] px-2.5 py-1.5 text-left transition-colors disabled:cursor-default disabled:opacity-45"
          :class="
            opt.value === modelValue
              ? 'bg-[var(--card-dark)] text-[var(--ink-on-dark)]'
              : activeIndex === idx
                ? 'bg-[#EFE8D8] text-[var(--ink-primary)]'
                : 'text-[var(--ink-primary)] hover:bg-[#EFE8D8]'
          "
          @mouseenter="activeIndex = idx"
          @click="selectOption(opt, false)"
        >
          <div class="min-w-0 flex-1">
            <div class="truncate text-[12px] font-semibold leading-snug">
              {{ opt.label }}
            </div>
            <div
              v-if="opt.description"
              class="mt-0.5 text-[10.5px] leading-snug"
              :class="
                opt.value === modelValue
                  ? 'text-[var(--ink-on-dark-muted)]'
                  : 'text-[var(--ink-muted)]'
              "
            >
              {{ opt.description }}
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <span
              v-if="opt.badge !== undefined && opt.badge !== ''"
              class="rounded-full px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums"
              :class="
                opt.value === modelValue
                  ? 'bg-white/15 text-[var(--ink-on-dark)]'
                  : 'bg-[#EFE8D8] text-[var(--ink-secondary)]'
              "
            >
              {{ opt.badge }}
            </span>
            <svg
              v-if="opt.value === modelValue"
              width="12"
              height="12"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.6"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M20 6L9 17l-5-5" />
            </svg>
          </div>
        </button>
      </div>
    </Transition>
  </Teleport>
</template>
