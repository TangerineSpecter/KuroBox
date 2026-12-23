<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useStudio } from "@/api/studio";
import { useSettingsStore } from "@/stores/settings";
import { formatBytes } from "@/utils/format";
import { openExternalUrl } from "@/api/tauri";
import type { AppSettings } from "@/types/media";
const store = useSettingsStore();
const { refresh, status, message, run, busy, cancel } = useStudio(null);
const reference = ref(true);
onMounted(refresh);
function change(e: Event, key: "originalPolicy" | "studioCacheMb" | "studioDays") {
  const value = (e.target as HTMLSelectElement).value;
  if (key === "originalPolicy") void store.updateSettings({ originalPolicy: value as AppSettings["originalPolicy"] });
  else void store.updateSettings({ [key]: Number(value) });
}
</script>
<template>
  <section class="studio-settings">
    <div>
      <strong>iCloud 原图加载</strong>
      <select aria-label="iCloud 原图加载" :value="store.settings.originalPolicy" @change="change($event,'originalPolicy')">
        <option value="manual">手动加载</option><option value="zoom">放大时加载</option>
        <option value="view">查看大图时加载</option><option value="offline">仅本地资源</option>
      </select>
    </div>
    <p>扫描不请求原图。仅本地模式也会停止从 iCloud 获取新的预览图。需要永久保留时，请用「原片另存为」。</p>
    <div>
      <strong>漫画上色 · ColorUNet</strong>
      <span>{{ status?.installed ? status.encoder ? "含参考封面" : "已安装基础包" : "未安装" }}</span>
      <label><input v-model="reference" type="checkbox"> 含封面编码器</label>
      <button v-if="busy" @click="cancel">取消</button>
      <template v-else>
        <button @click="run('install', { reference })">{{ status?.installed ? '校验并补齐' : reference ? '下载 122 MB' : '下载 66 MB' }}</button>
        <button @click="run('import', { reference })">导入目录</button>
        <button v-if="status?.installed" @click="run('remove')">移除模型</button>
      </template>
    </div>
    <p>可从 <button @click="openExternalUrl('https://huggingface.co/PianoNic/ColorUNet-Manga-61M/tree/effe966e86dcdb563dbdb9bf071a8991d5ccd26e/onnx')">PianoNic 模型页</button>
      获取 colorizer-ref-fp16.onnx、null-tokens.bin 和可选的 ref-encoder-fp16.onnx，放在同一目录。图片在本机处理。</p>
    <div>
      <strong>高清与上色缓存 · {{ formatBytes(status?.bytes ?? 0) }}</strong>
      <select aria-label="缓存容量" :value="store.settings.studioCacheMb || 1024" @change="change($event, 'studioCacheMb')">
        <option :value="512">512 MB</option><option :value="1024">1 GB</option><option :value="4096">4 GB</option>
      </select>
      <select aria-label="缓存天数" :value="store.settings.studioDays || 7" @change="change($event,'studioDays')">
        <option :value="1">1 天</option><option :value="7">7 天</option><option :value="30">30 天</option>
      </select>
      <button :disabled="busy" @click="run('clear')">清理缓存</button>
    </div>
    <details v-if="status?.history.length"><summary>最近导出的上色副本</summary>
      <p v-for="item in status.history" :key="item">{{ item.startsWith('/') ? item : '系统相册 · ' + item }}</p>
    </details>
    <p v-if="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
.studio-settings { display:grid; gap:8px; font-size:12px; padding:16px 0; }
.studio-settings > div { display:flex; align-items:center; flex-wrap:wrap; gap:8px; }
strong { margin-right:auto; font-size:13.5px; }
p { color:var(--ink-muted); line-height:1.6; overflow-wrap:anywhere; }
button, select { border-radius:12px; padding:4px 9px; background:var(--card-light); border:1px solid var(--card-border); cursor:pointer; }
</style>
