<script setup lang="ts">
withDefaults(
  defineProps<{
    id?: string;
    title: string;
    description?: string;
    badge?: string;
    badgeTone?: "ok" | "neutral" | "muted";
    busy?: boolean;
    busyLabel?: string;
    busyProgress?: string;
    percent?: number | null;
    cancelLabel?: string;
    confirmRemove?: boolean;
    confirmText?: string;
    confirmButtonLabel?: string;
    error?: string;
    compact?: boolean;
    highlighted?: boolean;
    cancelDisabled?: boolean;
  }>(),
  {
    badgeTone: "muted",
    busy: false,
    busyLabel: "正在处理…",
    percent: null,
    cancelLabel: "取消",
    confirmRemove: false,
    confirmButtonLabel: "确认卸载",
    compact: false,
    highlighted: false,
    cancelDisabled: false
  }
);

const emit = defineEmits<{
  cancel: [];
  "cancel-remove": [];
  "confirm-remove": [];
}>();
</script>

<template>
  <section
    :id="id"
    tabindex="-1"
    class="transition-shadow focus:outline-none"
    :class="[
      compact
        ? 'rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2.5'
        : 'rounded-[14px] border border-[var(--card-border)] bg-[var(--card-light)] px-3.5 py-3',
      { 'section-highlight': highlighted }
    ]"
  >
    <div class="flex items-start justify-between gap-3">
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-2">
          <strong
            :class="
              compact
                ? 'text-[12px] font-semibold text-[var(--ink-primary)]'
                : 'text-[13.5px] font-bold text-[var(--ink-primary)]'
            "
          >
            {{ title }}
          </strong>
          <span
            v-if="badge"
            class="inline-flex items-center rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
            :class="
              badgeTone === 'ok'
                ? 'border-[#CFE0C0] bg-[#EEF3E8] text-[#476633]'
                : badgeTone === 'neutral'
                  ? 'border-[#DFD5C2] bg-[#F2ECE0] text-[var(--ink-secondary)]'
                  : 'border-[var(--card-border)] bg-[#F4EFE2] text-[var(--ink-muted)]'
            "
          >
            {{ badge }}
          </span>
        </div>
        <p v-if="description" class="mt-0.5 text-[11.5px] leading-relaxed text-[var(--ink-muted)]">
          {{ description }}
        </p>
      </div>
      <slot name="header-right" />
    </div>

    <div
      v-if="busy || $slots.body"
      :class="compact ? 'mt-2' : 'mt-2.5 rounded-[10px] border border-[var(--divider-light)] bg-[#F7F2E7] px-3 py-2'"
    >
      <template v-if="busy">
        <div class="flex items-center justify-between gap-2 text-[11.5px]" role="status">
          <span class="min-w-0 truncate font-semibold text-[var(--ink-primary)]">{{ busyLabel }}</span>
          <div class="flex shrink-0 items-center gap-2">
            <span v-if="busyProgress" class="serif-num text-[11px] font-bold text-[var(--ink-secondary)]">
              {{ busyProgress }}
            </span>
            <button
              type="button"
              class="cursor-pointer rounded-[7px] border border-[var(--card-border)] bg-[var(--card-light)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
              :disabled="cancelDisabled"
              @click="emit('cancel')"
            >
              {{ cancelLabel }}
            </button>
          </div>
        </div>
        <div class="mt-1.5 h-[6px] overflow-hidden rounded-full bg-[#E5DEC9]">
          <div
            class="h-full rounded-full bg-[var(--accent-gold-bar)] transition-all duration-300"
            :class="{ 'animate-pulse': percent === null }"
            :style="{ width: `${percent ?? 35}%` }"
          ></div>
        </div>
      </template>
      <slot v-else name="body" />
    </div>

    <template v-if="!busy">
      <div
        v-if="confirmRemove"
        class="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#E5C8BE] bg-[#FAF0EC] px-3 py-2 text-[11.5px]"
      >
        <span class="font-medium text-[var(--accent-red)]">{{ confirmText }}</span>
        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            class="cursor-pointer rounded-[8px] border border-[var(--card-border)] bg-[var(--card-light)] px-2.5 py-1 text-[11px] font-semibold text-[var(--ink-secondary)] hover:bg-[#EFE8D8]"
            @click="emit('cancel-remove')"
          >
            取消
          </button>
          <button
            type="button"
            class="cursor-pointer rounded-[8px] bg-[var(--accent-red)] px-2.5 py-1 text-[11px] font-bold text-[#FAF6EE] hover:bg-[var(--accent-red-dark)]"
            @click="emit('confirm-remove')"
          >
            {{ confirmButtonLabel }}
          </button>
        </div>
      </div>
      <div v-else-if="$slots.actions" class="mt-2.5 flex flex-wrap items-center justify-between gap-2">
        <slot name="actions" />
      </div>
    </template>

    <slot name="footer" />

    <p
      v-if="error"
      role="alert"
      class="mt-2 rounded-[9px] border border-[#E5C8BE] bg-[#FAF0EC] px-2.5 py-1.5 text-[11.5px] text-[var(--accent-red)]"
    >
      {{ error }}
    </p>
  </section>
</template>
