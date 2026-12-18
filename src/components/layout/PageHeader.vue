<script setup lang="ts">
defineProps<{
  title: string;
  sub?: string;
  spinning?: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  randomClean: [];
}>();
</script>

<template>
  <header class="flex shrink-0 items-center justify-between gap-3">
    <div>
      <h1 class="text-[22px] leading-[1.2] font-extrabold text-[var(--ink-primary)]">
        {{ title }}
      </h1>
      <p v-if="sub" class="mt-0.5 text-[12.5px] text-[var(--ink-muted)]">
        {{ sub }}
      </p>
    </div>

    <div class="flex items-center gap-2.5">
      <button
        type="button"
        class="circle-btn"
        :class="{ spinning }"
        aria-label="增量重扫照片库"
        title="增量重扫全部已导入照片源"
        @click="emit('refresh')"
      >
        <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M21 12a9 9 0 1 1-2.64-6.36" />
          <path d="M21 4v5h-5" />
        </svg>
      </button>

      <button
        type="button"
        class="inline-flex cursor-pointer items-center gap-1.5 rounded-[12px] bg-[var(--accent-red)] px-3.5 py-2 text-[13px] font-bold text-[#FAF6EE] shadow-[0_3px_10px_rgba(169,81,64,0.24)] transition hover:-translate-y-[1px] hover:bg-[var(--accent-red-dark)]"
        @click="emit('randomClean')"
      >
        <span>随机整理 10 项</span>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M9 6l6 6-6 6" />
        </svg>
      </button>
    </div>
  </header>
</template>
