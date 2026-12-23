<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useStudio, type Action } from "@/api/studio";
import { useSettingsStore } from "@/stores/settings";
import { contentTagLabels, type MediaAssetDto } from "@/types/media";
import { formatBytes } from "@/utils/format";
import { fetchAssetsPage } from "@/api/commands";

const props = defineProps<{ asset: MediaAssetDto; entries: MediaAssetDto[]; zoomed: boolean }>();
const emit = defineEmits<{ display: [original: string, result: string, split: number]; lock: [busy: boolean] }>();
const asset = props.asset;
const { status, message, errors, refresh, run, busy, cancel } = useStudio(asset.id);
const settings = useSettingsStore();
const policy = computed(() => settings.settings.originalPolicy);
const cloud = asset.sourceType === "photokit";
const panel = ref(false);
const batch = ref(false);
const original = ref("");
const result = ref("");
const split = ref(100);
const quick = ref(false);
const side = ref(768);
const strength = ref(100);
const format = ref("png");
const quality = ref(95);
const tree = ref(true);
const copyColor = ref(false);
const skipDone = ref(true);
const reveal = ref(false);
const zip = ref(false);
const permit = ref(false);
const repaint = ref(new Set<number>());
const selected = ref(new Set<number>());
const list = ref<MediaAssetDto[]>([]);
const listing = ref(false);
const limit = ref(100);
const shown = computed(() => list.value.slice(0, limit.value));
const candidates = computed(() => list.value.filter(a => selected.value.has(a.id)));
const downloads = computed(() => candidates.value.filter(a => a.isCloudOnly));
const totalBytes = computed(() => downloads.value.every(a => a.fileSize > 0)
  ? formatBytes(downloads.value.reduce((n, a) => n + a.fileSize, 0)) : "大小未知");
const tags = computed(() => status.value?.tags ?? asset.contentTags ?? []);
const eligible = computed(() => tags.value.includes("colorable"));
const covers = computed(() => list.value.filter(a => a.contentTags?.includes("color")));
const cover = ref<number | null>(null);
const ready = computed(() => status.value?.installed && (!cover.value || status.value.encoder));
const watchOptions = [side, strength, cover];
const link = (key: string) => asset.thumbUrl + (asset.thumbUrl.includes("?") ? "&" : "?") + "studio=" + key;
const allowed = (a: MediaAssetDto) => a.contentTags?.includes("colorable") ||
  (copyColor.value && a.contentTags?.some(t => ["color", "low_saturation", "partial_color"].includes(t)));
const needsModel = computed(() => !batch.value || candidates.value.some(a =>
  repaint.value.has(a.id) || a.contentTags?.includes("colorable")));
function togglePage(a: MediaAssetDto) {
  if (selected.value.delete(a.id)) {
    repaint.value.delete(a.id);
  } else {
    selected.value.add(a.id);
    if (!allowed(a)) repaint.value.add(a.id);
  }
}
function selectAll() {
  repaint.value.clear();
  selected.value = new Set(list.value.filter(allowed).map(a => a.id));
}
function parentDir(filePath: string): string {
  const sep = Math.max(filePath.lastIndexOf("/"), filePath.lastIndexOf("\\"));
  return filePath.slice(0, sep + 1);
}
function loadList(items: MediaAssetDto[]) {
  list.value = items.filter(a => a.mediaType === "image" && !/\.gif$/i.test(a.filename));
  selectAll();
  const dir = parentDir(asset.externalId);
  cover.value = asset.sourceType === "local" ? covers.value.filter(a =>
    parentDir(a.externalId) === dir &&
    /^(cover|封面|0*1\D|0+\D)/i.test(a.filename)
  ).sort((a, b) => a.filename.localeCompare(b.filename))[0]?.id ?? null : null;
}
async function wholeFolder() {
  if (!asset.sourceRoot || listing.value) return;
  listing.value = true;
  const items: MediaAssetDto[] = [];
  try {
    for (;;) {
      const page = await fetchAssetsPage({ sourceRoot: asset.sourceRoot, mediaType: "image", limit: 200, offset: items.length });
      items.push(...page.items);
      if (!page.items.length || items.length >= page.totalCount) break;
    }
    loadList(items);
  } catch (e) { message.value = String(e); } finally { listing.value = false; }
}
watch(copyColor, enabled => {
  for (const item of list.value) {
    if (repaint.value.has(item.id) || item.contentTags?.includes("colorable")) continue;
    if (enabled && allowed(item)) selected.value.add(item.id);
    else selected.value.delete(item.id);
  }
});
watch(watchOptions, () => { result.value = ""; });
watch([original, result, split], () => emit("display", original.value, result.value, split.value));
watch(busy, v => emit("lock", v), { flush: "sync" });
async function act(action: Action, manual?: boolean | null) {
  const data = await run(action, {
    ids: action === "folder" ? candidates.value.map(a => a.id) : [asset.id],
    repaintIds: action === "folder" ? candidates.value.filter(a => repaint.value.has(a.id)).map(a => a.id) : [],
    reference: action === "install" || !!cover.value, cover: cover.value, manual, side: side.value, strength: strength.value,
    quality: quality.value, format: format.value, copyColor: copyColor.value, tree: tree.value,
    skipDone: action === "folder" && skipDone.value, zip: action === "folder" && zip.value,
    reveal: reveal.value, network: policy.value !== "offline" && (action === "folder" ? permit.value : true)
  });
  if (status.value) {
    asset.contentTags = status.value.tags;
    const current = list.value.find(row => row.id === asset.id);
    if (current) {
      current.contentTags = status.value.tags;
      if (!allowed(current) && !repaint.value.has(asset.id)) selected.value.delete(asset.id);
      else if (action === "manual") selected.value.add(asset.id);
    }
  }
  if (!data) return;
  if (status.value?.loaded) original.value = link("original");
  if (action === "original" || action === "manual") result.value = "";
  if (action === "preview" || action === "paint") {
    result.value = link(data.key);
    quick.value = action === "preview";
    split.value = 100;
  }
}
function autoLoad() {
  if (cloud && !original.value && !busy.value && (policy.value === "view" || (policy.value === "zoom" && props.zoomed))) void act("original");
}
watch(() => props.zoomed, autoLoad);
onMounted(async () => {
  await refresh();
  if (status.value?.loaded) original.value = link("original");
  if (status.value) asset.contentTags = status.value.tags;
  loadList(props.entries);
  autoLoad();
});
</script>

<template>
  <div class="studio" @click.stop @pointerdown.stop @keydown.stop>
    <div class="tools">
      <span v-if="result">{{ quick ? "快速预览" : "原尺寸上色" }}</span>
      <span v-else-if="original">✓ 已加载高清图</span>
      <button v-else :disabled="busy" @click="act('original')">{{ cloud && policy !== 'offline' ? '从 iCloud 加载高清原图' : '加载本地原图' }}</button>
      <button :disabled="busy" title="导出未编辑的原片，云端文件需要下载" @click="act('raw')">原片另存为</button>
      <button :aria-expanded="panel" :disabled="busy" class="gold" @click="panel = !panel">{{ panel ? "收起上色" : "AI 上色" }}</button>
      <template v-if="result">
        <label>对比 <input v-model.number="split" type="range" min="0" max="100" aria-label="上色对比"></label>
        <button :disabled="busy" @click="result = ''">返回原图</button>
      </template>
      <span v-if="status?.done">已导出</span>
      <span v-if="message" class="max-w-[36vw] break-all" :title="message" role="status">{{ message }}</span>
      <button v-if="busy" @click="cancel">取消</button>
    </div>
    <fieldset v-if="panel" :disabled="busy" class="box">
      <div class="tools">
        <button :aria-pressed="!batch" @click="batch = false">当前照片</button>
        <button :aria-pressed="batch" @click="batch = true">批量导出</button>
        <span v-if="!batch">{{ tags.map(t => contentTagLabels[t]).filter(Boolean).join(' · ') || '暂未分类' }}</span>
        <template v-if="!batch && !tags.includes('colorized')">
          <button v-if="!eligible && !tags.some(t=>['color','partial_color','low_saturation'].includes(t))" @click="act('manual', true)">确认为黑白线稿</button>
          <button v-if="eligible" @click="act('manual', false)">排除自动上色</button>
          <button v-if="status?.manual != null" @click="act('manual', null)">恢复识别</button>
        </template>
      </div>
      <p v-if="!batch && !eligible">可直接上色。系统会根据画面明暗自动重新配色，原图保持不变。</p>
      <div class="tools">
        <label>质量 <select v-model.number="side"><option :value="512">极速</option><option :value="768">标准</option><option :value="1024">超清分块</option></select></label>
        <label>色彩 {{ strength }}% <input v-model.number="strength" type="range" min="1" max="100"></label>
        <label>参考封面 <select v-model="cover"><option :value="null">不使用</option><option v-for="c in covers" :key="c.id" :value="c.id">{{ c.filename }}</option></select></label>
        <select v-model="format" aria-label="输出格式"><option value="png">PNG</option><option value="jpg">JPEG</option><option value="webp">WebP 无损</option></select>
        <label v-if="format === 'jpg'">质量 <input v-model.number="quality" type="number" min="1" max="100" class="w-12"></label>
      </div>
      <template v-if="batch">
        <div class="tools">
          <button @click="selectAll">全选可处理项</button><button @click="selected.clear(); repaint.clear()">清空</button>
          <button v-if="asset.sourceType === 'local' && asset.sourceRoot" :disabled="listing" @click="wholeFolder">{{ listing ? "正在加载…" : "加载整个扫描目录" }}</button>
          <label><input type="checkbox" v-model="copyColor">原样复制彩页</label>
          <label><input type="checkbox" v-model="skipDone">跳过已导出</label>
          <label><input type="checkbox" v-model="tree">保留目录</label>
          <label><input type="checkbox" v-model="zip">ZIP</label>
          <label v-if="!zip"><input type="checkbox" v-model="reveal">完成后打开</label>
        </div>
        <p>默认只上色可处理项。手动勾选跳过的图片可重新上色，忽略原配色和已导出标记。</p>
        <div class="pages">
          <div class="page" v-for="a in shown" :key="a.id" :title="a.filename">
            <label class="min-w-0">
              <input type="checkbox" :checked="selected.has(a.id)" @change="togglePage(a)">
              <span class="truncate">{{ a.filename }}</span>
            </label>
            <select v-if="selected.has(a.id) && allowed(a)" :aria-label="a.filename + ' 处理方式'"
              :value="repaint.has(a.id) ? 'repaint' : 'auto'"
              @change="($event.target as HTMLSelectElement).value === 'repaint' ? repaint.add(a.id) : repaint.delete(a.id)">
              <option value="auto">{{ a.contentTags?.includes('colorable') ? '自动上色' : '复制原图' }}</option>
              <option value="repaint">重新上色</option>
            </select>
            <small v-else>{{ selected.has(a.id) ? '重新上色' : '跳过' }}</small>
          </div>
          <button v-if="list.length > limit" @click="limit += 100">再显示 100 张</button>
        </div>
        <div class="tools">
          已选 {{ candidates.length }} / 已加载 {{ list.length }} 张 · 云端 {{ downloads.length }} 张（{{ totalBytes }}）
          <label v-if="policy !== 'offline' && candidates.some(a=>a.sourceType==='photokit')"><input type="checkbox" v-model="permit">允许按需下载 iCloud 原图</label>
          <button v-if="ready || !needsModel" class="gold" :disabled="!selected.size || listing" @click="act('folder')">{{ zip ? '导出 ZIP' : '选择目录并导出' }}</button>
        </div>
      </template>
      <div v-if="!ready && needsModel" class="tools">
        本机离线自动上色
        <button class="gold" @click="act('install')">下载上色扩展包（113 MB）</button>
        <button @click="act('import')">导入解压目录</button>
      </div>
      <div v-else-if="!batch" class="tools">
        <button @click="act('preview')">快速预览</button>
        <button class="gold" @click="act('paint')">高清上色</button>
        <button @click="act('save')">另存为</button>
        <button v-if="!cloud" @click="act('adjacent')">存到原图目录</button>
        <button v-if="settings.supportsSystemPhotos" @click="act('photos')">保存副本到相册</button>
        <span v-if="quick && result">保存时使用原图重新上色</span>
        <span v-if="cloud && !original">{{ policy === "offline" ? '仅使用本地资源' : '高清上色与保存会按需下载原图' }}</span>
      </div>
      <details v-if="errors.length"><summary>查看失败详情</summary><p v-for="(error, i) in errors" :key="i">{{ error }}</p></details>
    </fieldset>
  </div>
</template>

<style scoped>
.studio { font-size: 12px; color: #e6dec8; }
.tools { display:flex; flex-wrap:wrap; gap:6px 12px; align-items:center; justify-content:center; }
.box { display:grid; gap:9px; margin-top:9px; padding:12px; background:#ffffff09; border-radius:14px; max-height:34vh; overflow:auto; text-align:center; }
button, select { padding:5px 11px; border-radius:18px; background:#ffffff14; cursor:pointer; max-width:170px; }
select { background:var(--card-dark); }
button:hover, button[aria-pressed=true] { background:#ffffff2b; }
button.gold { background:var(--accent-gold); color:var(--card-dark); font-weight:700; }
:disabled { cursor:default; opacity:.6; }
label { display:flex; align-items:center; gap:5px; }
input { accent-color:var(--accent-gold); }
input[type=range] { width:90px; }
.pages { display:grid; grid-template-columns:repeat(auto-fill,minmax(180px,1fr)); gap:6px; max-height:95px; overflow:auto; text-align:left; }
.page { display:flex; align-items:center; gap:5px; min-width:0; }
.page small, .page select { margin-left:auto; flex-shrink:0; }
</style>
