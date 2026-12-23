<script setup lang="ts">
import { ref } from "vue";
import { tauriInvoke } from "@/api/tauri";
const busy = ref(false);
const props = defineProps<{ reason?: string }>();
const error = ref(props.reason || "");
async function resume(wipe: boolean) {
  busy.value = true;
  try {
    if (wipe) await tauriInvoke("clean_storage", {action:"wipe"});
    else await tauriInvoke("dismiss_cleanup");
  } catch (e) {
    error.value = String(e);
    busy.value = false;
  }
}
</script>
<template>
  <main class="grid h-screen place-items-center bg-[var(--bg-paper)]">
    <div class="max-w-md rounded-2xl border border-[var(--card-border)] bg-[var(--card-light)] p-6">
      <h1 class="font-bold">上次清除应用数据未完成</h1>
      <p class="my-4 text-sm">继续清除会移除剩余的模型、图库记录、缓存和设置并退出。原图和导出文件保留。已清除的数据无法恢复。</p>
      <p role="alert" class="break-all text-sm text-[var(--accent-red)]">{{ error }}</p>
      <button class="cursor-pointer rounded-lg border px-3 py-2 text-sm" :disabled="busy" @click="resume(false)">保留剩余数据并重启</button>
      <button class="ml-3 cursor-pointer rounded-lg bg-[var(--accent-red)] px-3 py-2 text-sm text-white" :disabled="busy" @click="resume(true)">继续清除并退出</button>
    </div>
  </main>
</template>
