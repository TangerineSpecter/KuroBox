<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";

const emit = defineEmits<{ load: [] }>();
const marker = ref<HTMLElement>();
let observer: IntersectionObserver | undefined;

onMounted(() => {
  const target = marker.value!;
  observer = new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting) emit("load");
  }, {
    root: target.closest(".overflow-y-auto"),
    rootMargin: "0px 0px 480px"
  });
  observer.observe(target);
});

onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
  <div ref="marker" class="py-2 text-center text-[12px] text-[var(--ink-muted)]">
    正在加载更多…
  </div>
</template>
