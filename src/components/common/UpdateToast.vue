<script setup lang="ts">
import { computed, ref } from "vue";
import { useUpdaterStore } from "@/stores/updater";
import { formatBytes } from "@/utils/format";

const updates = useUpdaterStore();
const expanded = ref(false);
const notes = computed(() => (updates.release?.notes || "").split(/\r?\n/)
  .map(line => line.trim()).filter(line => line && !line.startsWith("#"))
  .slice(0, 4).map(line => line.replace(/^[-*+]\s+/, "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/\*\*|`/g, "")).map(line => line.length > 72 ? line.slice(0, 71) + "…" : line));
const download = computed(() => updates.progress?.stage === "downloading" ? updates.progress : null);
</script>

<template>
  <aside v-if="updates.release" class="update-toast" aria-label="应用更新" @keydown.stop>
    <div class="flex items-center gap-2">
      <strong class="mr-auto text-sm">发现新版本 v{{ updates.release.version }}</strong>
      <template v-if="!updates.progress">
        <button class="install" :disabled="updates.busy || updates.blocked" @click="updates.install">立即更新</button>
        <button :aria-expanded="expanded" @click="expanded = !expanded">{{ expanded ? '收起 ▴' : '详情 ▾' }}</button>
        <button aria-label="忽略此版本" title="忽略此版本" class="text-lg" @click="updates.dismiss">×</button>
      </template>
    </div>
    <div role="status" class="mt-2">
      <template v-if="download">
        正在下载 {{ formatBytes(download.received) }}
        <template v-if="download.total"> / {{ formatBytes(download.total) }}</template>
        <progress class="mt-2 w-full" :value="download.total ? download.received : undefined" :max="download.total" />
      </template>
      <span v-else-if="updates.progress">{{ updates.progress.stage === "verifying" ? "正在校验签名…" : "正在安装，即将重启…" }}</span>
      <span v-else-if="updates.blocked">请等待图库任务结束后再更新</span>
      <span v-else-if="updates.message" role="alert">{{ updates.message }}</span>
      <span v-else>安装完成后将自动重启黑猫相册</span>
    </div>
    <div v-if="expanded || updates.message" class="mt-3 border-t border-white/20 pt-2">
      <ul v-if="expanded" class="list-disc space-y-1 pl-4">
        <li v-for="(note, i) in notes" :key="i">{{ note }}</li>
      </ul>
      <button class="mt-1 underline" @click="updates.openRelease">查看完整更新日志 ↗</button>
    </div>
  </aside>
</template>

<style scoped>
.update-toast {
  position: fixed;
  z-index: 45;
  top: 52px;
  right: 20px;
  width: 372px;
  max-width: calc(100vw - 40px);
  max-height: 75vh;
  overflow: auto;
  overflow-wrap: anywhere;
  padding: 14px 16px;
  background: var(--card-dark);
  color: var(--ink-on-dark);
  border: 1px solid var(--card-border);
  border-radius: 18px;
  box-shadow: 0 12px 36px rgba(24,22,18,.24);
  font-size: 12px;
  line-height: 1.6;
}
button { cursor: pointer; font-weight: 600; }
button:disabled { opacity: .55; cursor: wait; }
.install { padding: 5px 12px; border-radius: 20px; background: var(--bg-paper); color: var(--ink-primary); }
progress { accent-color: var(--accent-red); }
</style>
