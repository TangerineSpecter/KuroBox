<script setup lang="ts">
import { nextTick, onMounted, ref, watch } from "vue";

const props = withDefaults(
  defineProps<{
    src: string;
    alt?: string;
    loading?: "lazy" | "eager";
    decoding?: "async" | "sync" | "auto";
    imgClass?: string;
    compact?: boolean;
    label?: string;
  }>(),
  {
    alt: "",
    loading: "lazy",
    decoding: "async",
    imgClass: "object-cover",
    compact: false,
    label: "加载中…"
  }
);

const imgEl = ref<HTMLImageElement | null>(null);
const status = ref<"loading" | "loaded" | "error">(props.src ? "loading" : "error");
const instant = ref(false);

function syncFromElement() {
  const el = imgEl.value;
  if (!el) return;
  if (el.complete && el.naturalWidth > 0) {
    instant.value = true;
    status.value = "loaded";
  }
}

onMounted(() => {
  syncFromElement();
});

watch(
  () => props.src,
  async (nextSrc) => {
    instant.value = false;
    status.value = nextSrc ? "loading" : "error";
    await nextTick();
    syncFromElement();
  }
);
</script>

<template>
  <div class="relative isolate h-full w-full overflow-hidden">
    <img
      ref="imgEl"
      :src="src"
      :alt="alt"
      :loading="loading"
      :decoding="decoding"
      :class="[
        'h-full w-full',
        imgClass,
        instant
          ? 'transition-transform duration-200 ease-out'
          : 'transition-[opacity,transform] duration-300 ease-out',
        status === 'loaded' ? 'opacity-100' : 'opacity-0'
      ]"
      @load="status = 'loaded'"
      @error="status = 'error'"
    />

    <Transition name="thumb-overlay-fade">
      <div
        v-if="status === 'loading'"
        class="thumb-shimmer pointer-events-none absolute inset-0 flex items-center justify-center"
      >
        <div
          v-if="!compact"
          class="relative z-[1] inline-flex items-center gap-1.5 rounded-full bg-black/25 px-2.5 py-1 text-[11px] font-medium text-[#CFC7B5]/85 backdrop-blur-[2px]"
        >
          <span class="h-3 w-3 animate-spin rounded-full border-[1.5px] border-[#D6B86C]/30 border-t-[#D6B86C]/85"></span>
          <span>{{ label }}</span>
        </div>
      </div>
    </Transition>

    <div
      v-if="status === 'error'"
      class="pointer-events-none absolute inset-0 flex items-center justify-center bg-[#26231D]"
    >
      <span v-if="!compact" class="text-[11px] text-[#9D978B]">暂无法加载</span>
    </div>
  </div>
</template>

<style scoped>
.thumb-shimmer {
  background: linear-gradient(135deg, #2b2822 0%, #23211c 100%);
}

.thumb-shimmer::after {
  content: "";
  position: absolute;
  inset: 0;
  background: linear-gradient(
    110deg,
    transparent 20%,
    rgba(247, 243, 233, 0.07) 44%,
    rgba(214, 184, 108, 0.11) 52%,
    transparent 76%
  );
  transform: translate3d(-100%, 0, 0);
  animation: thumbShimmerSweep 1.7s ease-in-out infinite;
}

.thumb-overlay-fade-leave-active {
  transition: opacity 0.25s ease-out;
}

.thumb-overlay-fade-leave-to {
  opacity: 0;
}

@keyframes thumbShimmerSweep {
  0% {
    transform: translate3d(-100%, 0, 0);
  }
  100% {
    transform: translate3d(100%, 0, 0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .thumb-shimmer::after {
    animation: none;
    transform: none;
    opacity: 0.45;
  }
}
</style>
