<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { tauriInvoke } from "@/api/tauri";
import { invokeRevealInFinder } from "@/api/commands";
import { useSettingsStore } from "@/stores/settings";
import { useLibraryStore } from "@/stores/library";
import { useCleanupStore } from "@/stores/cleanup";
import { useSearchStore } from "@/stores/search";
import { formatBytes } from "@/utils/format";

interface Report {
  total: number;
  classifier: number;
  text_search: number;
  paint: number;
  cache: number;
  managed: number;
  search: number;
  released: number;
  reset: boolean;
  details: { label: string; bytes: number; path: string }[];
  warnings: string[];
}
const props = defineProps<{ revision: number }>();
const settings = useSettingsStore();
const library = useLibraryStore();
const cleanup = useCleanupStore();
const searchStore = useSearchStore();
const report = ref<Report>();
const notice = ref("");
const busy = ref(false);
const loading = ref(false);
const details = ref(false);
const actions = {
  cache: ["清理缓存", "未另存的上色结果会被清除，高清原图可能需要重新下载。保留分类、搜索和整理记录。"],
  reset: ["清空扫描记录", "清除扫描来源、整理标记、分析与搜索数据、上色导出记录和缓存。下次需要重新添加来源并扫描。模型、清理历史和偏好保留。"],
  wipe: ["清除全部数据并退出", "卸载前使用。将移除全部已安装扩展包与模型、图库记录、缓存、历史和设置。完成后请自行将应用移到废纸篓。"]
};
type Action = keyof typeof actions;
const confirm = ref<Action>();
const rows = computed(() => {
  const r = report.value;
  return r ? [
    { name: "照片分类模型", bytes: r.classifier, target: "classification-settings" },
    { name: "自然语言搜图包", bytes: r.text_search ?? 0, target: "search-settings" },
    { name: "漫画上色模型", bytes: r.paint, target: "paint-settings" },
    { name: "照片数据与缓存", bytes: r.total - r.classifier - (r.text_search ?? 0) - r.paint, target: "" }
  ] : [];
});
let serial = 0;
async function refresh() {
  if (busy.value) return;
  const id = ++serial;
  loading.value = true;
  try {
    const r = await tauriInvoke<Report>("storage_report");
    if (id === serial) report.value = r;
  } catch (e) { notice.value = String(e); }
  finally { if (id === serial) loading.value = false; }
}
onMounted(refresh);
watch(() => [props.revision, settings.semanticBusy, searchStore.textModelBusy, library.scanProgress.isRunning], () => {
  if (!settings.semanticBusy && !searchStore.textModelBusy && !library.scanProgress.isRunning) void refresh();
});
function manage(id: string) {
  const target = document.getElementById(id);
  target?.scrollIntoView({ block: "center" });
  target?.focus({ preventScroll: true });
}
async function clean() {
  const action = confirm.value;
  if (!action || busy.value) return;
  busy.value = true;
  ++serial;
  loading.value = false;
  notice.value = "正在清理，请稍候…";
  try {
    const result = await tauriInvoke<Report>("clean_storage", { action });
    if (action === "wipe") return;
    report.value = result;
    confirm.value = undefined;
    notice.value = result.warnings.length
      ? "部分项目需核对，请查看上方提示。"
      : "清理完成 · 已释放约 " + formatBytes(result.released) + " · 剩余 " + formatBytes(result.total);
    if (result.reset) {
      await library.refreshFromBackend(true);
      await cleanup.refreshSwipeDeck();
      await settings.refreshCapabilities();
    }
  } catch (e) {
    notice.value = String(e);
    if (action === "wipe" && await tauriInvoke<boolean>("storage_pending").catch(() => false)) {
      window.dispatchEvent(new CustomEvent("kurobox-cleanup-interrupted", { detail: notice.value }));
      return;
    }
  } finally { busy.value = false; }
}
async function reveal(path: string) {
  try { await invokeRevealInFinder(path); }
  catch (e) { notice.value = String(e); }
}
</script>

<template>
  <section class="storage" :aria-busy="busy || loading">
    <header>
      <strong>存储空间</strong>
      <button type="button" :disabled="busy || loading" @click="refresh">{{ loading ? "统计中…" : "刷新" }}</button>
    </header>
    <template v-if="report">
      <p>已使用 {{ formatBytes(report.total) }} · 可清理约 {{ formatBytes(report.cache) }}</p>
      <div class="meter" aria-hidden="true">
        <span v-for="row in rows" :key="row.name" :style="{ width: row.bytes / Math.max(1, report.total) * 100 + '%' }"></span>
      </div>
      <div class="row" v-for="row in rows" :key="row.name">
        <span>{{ row.name }}</span><span>{{ formatBytes(row.bytes) }}</span>
        <button v-if="row.target" type="button" :disabled="busy" @click="manage(row.target)">管理</button>
        <button v-else type="button" :disabled="busy" @click="confirm = 'cache'">清理缓存</button>
      </div>
      <div class="row">
        <label>图片缓存上限
          <select :disabled="busy" :value="settings.settings.studioCacheMb || 1024"
            @change="settings.updateSettings({studioCacheMb: Number(($event.target as HTMLSelectElement).value)})">
            <option value="512">512 MB</option><option value="1024">1 GB</option><option value="4096">4 GB</option>
          </select>
        </label>
        <button type="button" :aria-expanded="details" @click="details = !details">{{ details ? "收起详情" : "查看详情" }}</button>
      </div>
      <div v-if="details" class="detail">
        <label>高清原图和上色缓存保留
          <select :disabled="busy" :value="settings.settings.studioDays || 7"
            @change="settings.updateSettings({studioDays: Number(($event.target as HTMLSelectElement).value)})">
            <option v-for="n in [1,7,30]" :key="n" :value="n">{{ n }} 天</option>
          </select>
        </label>
        <p>图片缓存包含缩略图、高清原图和上色结果。超出上限时自动回收。分析和搜索数据会保留。</p>
        <div v-for="item in report.details" :key="item.label + item.path">
          <b>{{ item.label }} · {{ formatBytes(item.bytes) }}</b>
          <button type="button" class="path" @click="reveal(item.path)" title="在访达中显示">{{ item.path }}</button>
        </div>
        <p>系统管理的网页数据可能重新生成，不计入预计释放量。其他文件仅展示，不会自动删除。</p>
      </div>
      <div class="row danger">
        <button type="button" :disabled="busy" @click="confirm = 'reset'">清空扫描记录</button>
        <button type="button" :disabled="busy" @click="confirm = 'wipe'">清除全部数据并退出</button>
      </div>
      <div v-if="confirm" class="detail" role="group" :aria-label="actions[confirm][0]">
        <strong>确认{{ actions[confirm][0] }}？</strong>
        <p v-if="!report.warnings.length">
          {{ confirm === 'reset' ? '缓存和搜索数据约' : '预计释放约' }}
          {{ formatBytes(confirm === 'wipe' ? report.managed : report.cache + (confirm === 'reset' ? report.search : 0)) }}
        </p>
        <p>{{ actions[confirm][1] }}原照片和已保存的副本不受影响。</p>
        <div class="row">
          <button type="button" :disabled="busy" @click="confirm = undefined">取消</button>
          <button class="destructive" type="button" :disabled="busy" @click="clean">确认{{ actions[confirm][0] }}</button>
        </div>
      </div>
      <div v-if="report.warnings.length" role="alert">
        <strong>部分占用无法统计或清理，请检查后重试</strong>
        <p v-for="(warning, i) in report.warnings" :key="i">{{ warning }}</p>
      </div>
    </template>
    <p v-if="notice" role="status">{{ notice }}</p>
  </section>
</template>

<style scoped>
.storage { padding:14px; background:var(--card-light); border:1px solid var(--card-border); border-radius:14px; font-size:13px; color:var(--ink-primary); font-variant-numeric:tabular-nums; overflow-wrap:anywhere }
header,.row { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap }
.row { margin-top:10px }
.row span:first-child { flex:1 }
.row span:nth-child(2),p { color:var(--ink-secondary); font-size:12px }
p { margin:5px 0 }
button,select { border-radius:9px; padding:5px 10px; font-size:12px; font-weight:600; cursor:pointer; background:var(--bg-paper); border:1px solid var(--card-border) }
button:disabled { opacity:.5; cursor:default }
button:hover { border-color:var(--ink-muted) }
.meter { display:flex; height:7px; border-radius:8px; overflow:hidden; margin:10px 0 14px; background:var(--divider-light) }
.meter span { background:#507693 }
.meter span:nth-child(2) { background:#d2a550 }
.meter span:last-child { background:#849f8a }
.row button { min-width:72px }
.detail { margin-top:10px; padding:12px; border-radius:10px; background:var(--bg-paper); font-size:12px }
.path { display:block; text-align:left; color:var(--accent-blue); font-weight:400; border:none; padding:2px 0 8px; word-break:break-all; user-select:text }
.danger { border-top:1px solid var(--divider-light); padding-top:10px }
.danger button { background:transparent; border:none; padding:4px 0 }
.danger button:last-child,[role=alert] { color:var(--accent-red) }
.destructive { color:white; background:var(--accent-red) }
</style>
