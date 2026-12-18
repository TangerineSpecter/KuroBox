<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import KuroCatLoader from "@/components/mascot/KuroCatLoader.vue";
import type { MediaAssetDto } from "@/types/media";
import { formatBytes, toHdThumbUrl } from "@/utils/format";

// 调用方按资产 ID 设置 key，使请求、动画和重试计时器随切图一起销毁。
const props = defineProps<{
  asset: MediaAssetDto;
  lightbox?: boolean;
  transform?: string;
  dragging?: boolean;
}>();
defineEmits<{ zoom: [] }>();

const asset = props.asset;
const native = /^(thumb:\/\/|https?:\/\/thumb\.localhost\/)/.test(asset.thumbUrl);
const gif = native && asset.mediaType === "image" && /\.gif$/i.test(asset.filename);
const tooLarge = gif && asset.fileSize > 32 * 1024 * 1024;
const cloud = asset.sourceType === "photokit";
const baseReady = ref(false);
const hdReady = ref(false);
const hdFailed = ref(false);
const gifReady = ref(false);
const gifFailed = ref(false);
const baseAttempt = ref(0);
const attempt = ref(0);
const gifAttempt = ref(0);
const visible = computed(() => gifReady.value || hdReady.value || baseReady.value);
let timer: ReturnType<typeof setTimeout> | undefined;
onBeforeUnmount(() => clearTimeout(timer));

function url(src: string, query: string, retry: number) {
  if (!native) return src;
  return src + (src.includes("?") ? "&" : "?") + query + (retry ? "&retry=" + retry : "");
}

const baseUrl = computed(() => url(asset.thumbUrl, "preview=1", baseAttempt.value));
const hdUrl = computed(() => url(toHdThumbUrl(asset.thumbUrl), "preview=1", attempt.value));
const gifUrl = computed(() => url(asset.thumbUrl, cloud && gifAttempt.value ? "gif=icloud" : "gif=local", gifAttempt.value));

function retry() {
  hdFailed.value = false;
  attempt.value++;
  if (!baseReady.value) baseAttempt.value++;
}

function hdError() {
  if (native && !attempt.value && !gifReady.value) {
    timer = setTimeout(retry, 1200);
  } else {
    hdFailed.value = true;
  }
}

function loadGif() {
  gifFailed.value = false;
  gifAttempt.value++;
}

const imageClass = computed(() => props.lightbox
  ? ['max-h-full max-w-full rounded-[10px] object-contain shadow-xl transition', props.dragging ? 'duration-0' : 'duration-200 ease-out']
  : 'absolute inset-0 h-full w-full object-contain');
</script>

<template>
  <div v-if="!visible" class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 text-xs text-[#CFC7B5]">
    <span v-if="hdFailed">暂时无法显示预览</span>
    <KuroCatLoader v-else size="lg" label="正在加载预览…" />
  </div>
  <img
    v-if="native && !hdReady && !gifReady"
    v-show="baseReady"
    :src="baseUrl" :alt="asset.filename" draggable="false"
    :class="imageClass" :style="{ transform }"
    @load="baseReady = true" @click.stop="$emit('zoom')"
  />
  <img
    v-if="!gifReady && (!gif || tooLarge || gifFailed || gifAttempt)"
    v-show="hdReady"
    :key="hdUrl" :src="hdUrl" :alt="asset.filename" draggable="false"
    :class="imageClass" :style="{ transform }"
    @load="hdReady = true" @error="hdError" @click.stop="$emit('zoom')"
  />
  <img
    v-if="gif && !tooLarge"
    v-show="gifReady"
    :key="gifUrl" :src="gifUrl" :alt="asset.filename" draggable="false"
    :class="imageClass" :style="{ transform }"
    @load="gifReady = true" @error="gifFailed = true" @click.stop="$emit('zoom')"
  />
  <div
    v-if="native && props.lightbox && baseReady && !hdReady && !hdFailed && !gifReady"
    class="pointer-events-none absolute bottom-3 left-1/2 z-10 -translate-x-1/2 rounded-full bg-black/65 px-3 py-1 text-[11px] whitespace-nowrap text-[#E6DEC8]"
  >
    正在加载高清预览…
  </div>
  <div
    v-if="!gifReady && (hdFailed || gifFailed || tooLarge || gifAttempt)"
    class="absolute bottom-3 left-1/2 z-10 flex -translate-x-1/2 cursor-default items-center gap-3 rounded-xl bg-black/80 px-3 py-2 text-xs whitespace-nowrap text-white"
    @pointerdown.stop @click.stop
  >
    <button v-if="hdFailed" type="button" class="cursor-pointer text-[var(--accent-gold)] hover:underline" @click="retry">
      {{ baseReady ? "已显示缩略图 · 重试高清" : "重试预览" }}
    </button>
    <span v-if="tooLarge">GIF 超过 32 MB，仅显示静态预览</span>
    <button v-else-if="gifFailed" type="button" class="cursor-pointer text-[var(--accent-gold)] hover:underline" @click="loadGif">
      {{ cloud ? (gifAttempt ? "重试从 iCloud 加载动图" : "从 iCloud 加载动图") : "动图加载失败 · 重试" }}
      <span v-if="cloud && asset.fileSize">（{{ formatBytes(asset.fileSize) }}）</span>
    </button>
    <span v-else-if="gifAttempt">正在加载动图…</span>
  </div>
</template>
