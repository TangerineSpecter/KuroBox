<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";

const props = withDefaults(
  defineProps<{
    happy?: boolean;
    hovered?: boolean;
  }>(),
  {
    happy: false,
    hovered: false
  }
);

const CAT_LINES = [
  "听猫一席话，如听猫一席话。",
  "删掉的照片，就不再占空间了喵。",
  "今天没整理的照片，明天还是没整理。",
  "两张一样的照片，其实长得一模一样。",
  "只要我待在纸箱里，我就在纸箱里。",
  "上次看这些照片，还是在上次。",
  "大视频之所以大，是因为它占的地方大。",
  "本地离线分析，就是不联网在本地分析。",
  "往年今日的照片，都是往年今天拍的。",
  "纸箱很暖和，因为暖和的纸箱不冷。",
  "能留下的照片，都是你没删掉的照片。",
  "相册变轻了，主要是因为照片变少了。",
  "你点一下我，我就说下一句喵。",
  "每一张模糊的照片，都不太清楚。",
  "只要不打开这个相册，它就不会自己整理。",
  "截图截得越多，屏幕截图就越多。",
  "按时间排好序，就会按时间排列。",
  "猫睡觉的时候，一般都是闭着眼睛的。",
  "放进最近删除的，就是最近删掉的。",
  "多拍一张连拍，就会多出一张相似照片。",
  "没扫完的时候，说明它还在扫描中。",
  "这个气泡一出现，我就正在说话喵。",
  "硬盘满的时候，就说明空间不太够了。",
  "整理完了以后，就算整理完了喵。",
  "看完了这一句，下一句还是差不多的话。",
  "在纸箱外面的，都是没进纸箱的。",
  "我是作者丢失的橘子开发的，因为丢失的橘子开发了我喵。",
  "开发者是丢失的橘子，但丢的不是我喵。"
];

const HOVER_LINES = [
  "呼噜呼噜…再摸一会儿嘛喵~",
  "咕噜咕噜，手感不错吧？",
  "别停别停，正好挠到痒处了喵。",
  "哼，才不是喜欢被摸才眯眼的。",
  "被你夸得尾巴都要翘上天了喵！",
  "贴贴～今天也一起把相册变轻吧。",
  "耳朵给你摸，但小鱼干不能少喵。",
  "呼噜声已开启，当前功率 100%。",
  "嘿嘿，点进来看看照片库分析嘛~",
  "摸猫免费，顺手清两张废片不亏。",
  "好舒服呀，本猫差点又要睡着了。",
  "被摸得小心心都飘起来了喵~",
  "你一靠近，我就自动开启呼噜模式。",
  "再摸下去，毛都要被你摸顺滑了喵。",
  "喜欢我就多停一会儿，我不收门票。",
  "虽然在呼噜，但我还是只高冷黑猫。"
];

type BubbleMode = "idle" | "hover";
type IdleAction = "none" | "peek" | "tilt" | "knead" | "wave" | "blep" | "nap";

const IDLE_ACTIONS: Exclude<IdleAction, "none">[] = [
  "peek",
  "tilt",
  "knead",
  "wave",
  "blep",
  "nap"
];

const IDLE_ACTION_DURATION: Record<Exclude<IdleAction, "none">, number> = {
  peek: 3200,
  tilt: 2800,
  knead: 2600,
  wave: 2600,
  blep: 3200,
  nap: 3600
};

function createShuffleDeck<T>(items: T[]) {
  let deck: number[] = [];
  let lastIndex = -1;

  function refill() {
    const next = items.map((_, idx) => idx);
    for (let i = next.length - 1; i > 0; i -= 1) {
      const j = Math.floor(Math.random() * (i + 1));
      [next[i], next[j]] = [next[j], next[i]];
    }
    if (next.length > 1 && next[next.length - 1] === lastIndex) {
      [next[0], next[next.length - 1]] = [next[next.length - 1], next[0]];
    }
    deck = next;
  }

  return function pick(): T {
    if (deck.length === 0) {
      refill();
    }
    const idx = deck.pop()!;
    lastIndex = idx;
    return items[idx];
  };
}

const pickIdleLine = createShuffleDeck(CAT_LINES);
const pickHoverLine = createShuffleDeck(HOVER_LINES);
const pickIdleAction = createShuffleDeck(IDLE_ACTIONS);

const svgRef = ref<SVGSVGElement | null>(null);
const pupilOffset = ref({ x: 0, y: 0 });

const bubbleVisible = ref(false);
const bubbleText = ref("");
const bubbleSeq = ref(0);
const bubbleMode = ref<BubbleMode>("idle");
const bubbleHovered = ref(false);
const idleAction = ref<IdleAction>("none");

let showTimer: number | null = null;
let hideTimer: number | null = null;
let idleActionStartTimer: number | null = null;
let idleActionEndTimer: number | null = null;
let isUnmounted = false;

function randomBetween(min: number, max: number): number {
  return Math.floor(min + Math.random() * (max - min));
}

function clearShowTimer() {
  if (showTimer !== null) {
    window.clearTimeout(showTimer);
    showTimer = null;
  }
}

function clearHideTimer() {
  if (hideTimer !== null) {
    window.clearTimeout(hideTimer);
    hideTimer = null;
  }
}

function clearTimers() {
  clearShowTimer();
  clearHideTimer();
}

function clearIdleActionTimers() {
  if (idleActionStartTimer !== null) {
    window.clearTimeout(idleActionStartTimer);
    idleActionStartTimer = null;
  }
  if (idleActionEndTimer !== null) {
    window.clearTimeout(idleActionEndTimer);
    idleActionEndTimer = null;
  }
}

function stopIdleAction() {
  clearIdleActionTimers();
  idleAction.value = "none";
}

function scheduleNextIdleAction(minMs = 5000, maxMs = 9000) {
  clearIdleActionTimers();
  if (isUnmounted || props.hovered || props.happy) return;
  idleActionStartTimer = window.setTimeout(() => {
    idleActionStartTimer = null;
    if (isUnmounted || props.hovered || props.happy) return;
    if (document.hidden) {
      scheduleNextIdleAction(4000, 6500);
      return;
    }
    const action = pickIdleAction();
    idleAction.value = action;
    idleActionEndTimer = window.setTimeout(() => {
      idleActionEndTimer = null;
      idleAction.value = "none";
      if (!isUnmounted && !props.hovered && !props.happy) {
        scheduleNextIdleAction();
      }
    }, IDLE_ACTION_DURATION[action]);
  }, randomBetween(minMs, maxMs));
}

function calcStayDuration(text: string): number {
  return Math.min(5800, Math.max(3800, 3200 + text.length * 100));
}

function scheduleNextShow(minMs = 3500, maxMs = 7200) {
  clearShowTimer();
  if (isUnmounted) return;
  showTimer = window.setTimeout(() => {
    showTimer = null;
    if (isUnmounted) return;
    if (document.hidden) {
      scheduleNextShow(4000, 6500);
      return;
    }
    showBubble();
  }, randomBetween(minMs, maxMs));
}

function scheduleHide(delayMs: number) {
  clearHideTimer();
  if (isUnmounted || bubbleHovered.value || props.hovered) return;
  hideTimer = window.setTimeout(() => {
    hideTimer = null;
    if (isUnmounted || bubbleHovered.value || props.hovered) return;
    bubbleVisible.value = false;
    scheduleNextShow();
  }, delayMs);
}

function showBubble(mode: BubbleMode = "idle") {
  if (isUnmounted) return;
  clearShowTimer();
  const next = mode === "hover" ? pickHoverLine() : pickIdleLine();
  bubbleMode.value = mode;
  bubbleText.value = next;
  bubbleSeq.value += 1;
  bubbleVisible.value = true;
  if (mode === "hover" && props.hovered) {
    clearHideTimer();
    return;
  }
  scheduleHide(calcStayDuration(next));
}

function sayNext() {
  showBubble(props.hovered ? "hover" : "idle");
}

function handleBubbleMouseEnter() {
  bubbleHovered.value = true;
  clearHideTimer();
}

function handleBubbleMouseLeave() {
  bubbleHovered.value = false;
  if (!props.hovered && bubbleVisible.value) {
    scheduleHide(1800);
  }
}

function handleVisibilityChange() {
  if (isUnmounted) return;
  if (document.hidden) {
    clearTimers();
    stopIdleAction();
    return;
  }
  if (bubbleVisible.value) {
    if (!bubbleHovered.value && !props.hovered) {
      scheduleHide(2200);
    }
  } else if (props.hovered) {
    showBubble("hover");
  } else {
    scheduleNextShow(1200, 2400);
  }
  if (!props.hovered && !props.happy) {
    scheduleNextIdleAction(2200, 4200);
  }
}

function handleMouseMove(e: MouseEvent) {
  const el = svgRef.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (rect.width === 0) return;

  const cx = rect.left + rect.width * 0.57;
  const cy = rect.top + rect.height * 0.42;
  const dx = e.clientX - cx;
  const dy = e.clientY - cy;
  const dist = Math.hypot(dx, dy) || 1;
  const maxShift = 2.1;
  const factor = Math.min(1, dist / 220) * maxShift;

  pupilOffset.value = {
    x: Number(((dx / dist) * factor).toFixed(2)),
    y: Number(((dy / dist) * factor).toFixed(2))
  };
}

watch(
  () => props.hovered,
  (isHovered, wasHovered) => {
    if (isHovered && !wasHovered) {
      stopIdleAction();
      showBubble("hover");
    } else if (!isHovered && wasHovered) {
      bubbleHovered.value = false;
      if (bubbleVisible.value) {
        scheduleHide(1400);
      }
      if (!props.happy) {
        scheduleNextIdleAction(2600, 4600);
      }
    }
  }
);

watch(
  () => props.happy,
  (isHappy, wasHappy) => {
    if (isHappy && !wasHappy) {
      stopIdleAction();
      showBubble(props.hovered ? "hover" : "idle");
    } else if (!isHappy && wasHappy && !props.hovered) {
      scheduleNextIdleAction(2600, 4600);
    }
  }
);

onMounted(() => {
  isUnmounted = false;
  window.addEventListener("mousemove", handleMouseMove, { passive: true });
  document.addEventListener("visibilitychange", handleVisibilityChange);
  scheduleNextShow(1200, 2000);
  scheduleNextIdleAction(2800, 4800);
});

onBeforeUnmount(() => {
  isUnmounted = true;
  clearTimers();
  stopIdleAction();
  window.removeEventListener("mousemove", handleMouseMove);
  document.removeEventListener("visibilitychange", handleVisibilityChange);
});
</script>

<template>
  <Transition name="cat-bubble">
    <div
      v-if="bubbleVisible"
      role="status"
      aria-live="polite"
      title="点一下听下一句"
      class="cat-speech-bubble absolute right-[14px] top-[10px] z-[3] max-w-[225px] cursor-pointer select-none rounded-[14px] border bg-[#FFFDF7] px-3 py-1.5 text-[11.5px] leading-[1.35] font-medium text-[var(--ink-primary)] shadow-[0_4px_12px_rgba(45,38,26,0.08)] transition-colors duration-200"
      :class="bubbleMode === 'hover' ? 'border-[#E4BEB7]' : 'border-[#D9CEB8]'"
      @click.stop="sayNext"
      @mouseenter="handleBubbleMouseEnter"
      @mouseleave="handleBubbleMouseLeave"
    >
      <span :key="bubbleSeq" class="cat-bubble-text block">{{ bubbleText }}</span>
      <span
        aria-hidden="true"
        class="pointer-events-none absolute right-[44px] -bottom-[5px] h-2.5 w-2.5 rotate-45 border-r border-b bg-[#FFFDF7] transition-colors duration-200"
        :class="bubbleMode === 'hover' ? 'border-[#E4BEB7]' : 'border-[#D9CEB8]'"
      ></span>
    </div>
  </Transition>

  <svg
    ref="svgRef"
    :class="['cat-svg', idleAction !== 'none' ? `idle-${idleAction}` : '']"
    class="pointer-events-none absolute right-[6px] -bottom-[8px] z-[1] h-[156px] w-[172px] overflow-visible"
    viewBox="0 0 150 136"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <defs>
      <radialGradient id="kuroPlushHead" cx="42%" cy="32%" r="68%">
        <stop offset="0%" stop-color="#323338" />
        <stop offset="48%" stop-color="#1A1B1E" />
        <stop offset="100%" stop-color="#0E0F11" />
      </radialGradient>
      <radialGradient id="kuroPlushEar" cx="45%" cy="35%" r="65%">
        <stop offset="0%" stop-color="#2D2E33" />
        <stop offset="100%" stop-color="#121315" />
      </radialGradient>
      <radialGradient id="kuroPlushPaw" cx="40%" cy="30%" r="68%">
        <stop offset="0%" stop-color="#35363C" />
        <stop offset="55%" stop-color="#1A1B1E" />
        <stop offset="100%" stop-color="#0E0F11" />
      </radialGradient>
      <radialGradient id="kuroLimeIris" cx="46%" cy="42%" r="55%">
        <stop offset="0%" stop-color="#D7F94A" />
        <stop offset="68%" stop-color="#BBE622" />
        <stop offset="100%" stop-color="#96C212" />
      </radialGradient>
      <radialGradient id="kuroPinkBlush" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="#E68B98" stop-opacity="0.72" />
        <stop offset="55%" stop-color="#D97A88" stop-opacity="0.32" />
        <stop offset="100%" stop-color="#D97A88" stop-opacity="0" />
      </radialGradient>
      <linearGradient id="kuroKraftFront" x1="28" y1="80" x2="146" y2="136" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#D5A66E" />
        <stop offset="55%" stop-color="#C59156" />
        <stop offset="100%" stop-color="#B27D44" />
      </linearGradient>
      <linearGradient id="kuroKraftFlap" x1="28" y1="74" x2="144" y2="90" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#DFB681" />
        <stop offset="100%" stop-color="#C9965B" />
      </linearGradient>
    </defs>

    <!-- Wagging Plush Tail -->
    <g class="cat-tail">
      <path
        d="M112 78 C126 76 135 66 139 54 C140.5 49.5 145 50 144 55 C140 71 128 84 111 85 Z"
        fill="url(#kuroPlushHead)"
      />
    </g>

    <!-- Box interior dark back rim -->
    <path d="M36 78 L138 78 L142 86 L32 86 Z" fill="#9A6B39" />

    <!-- Animated Cat Head & Ears -->
    <g class="cat-head-stage">
      <g class="cat-head-group">
      <g transform="translate(45, 22)">
        <g class="cat-heart cat-heart-1">
          <path
            d="M6.5 11.2 C5.9 10.7 1 7.4 1 4 C1 2.2 2.4 0.9 4.1 0.9 C5.1 0.9 6 1.5 6.5 2.3 C7 1.5 7.9 0.9 8.9 0.9 C10.6 0.9 12 2.2 12 4 C12 7.4 7.1 10.7 6.5 11.2 Z"
            fill="#E64A45"
            stroke="#4D1E1C"
            stroke-width="1.2"
            stroke-linejoin="round"
          />
          <circle cx="3.8" cy="3.6" r="0.9" fill="#FF9E99" opacity="0.85" />
        </g>
      </g>
      <g transform="translate(111, 18)">
        <g class="cat-heart cat-heart-2">
          <path
            d="M6 10.4 C5.5 9.9 1 6.9 1 3.7 C1 2 2.3 0.9 3.8 0.9 C4.7 0.9 5.5 1.4 6 2.1 C6.5 1.4 7.3 0.9 8.2 0.9 C9.7 0.9 11 2 11 3.7 C11 6.9 6.5 9.9 6 10.4 Z"
            fill="#E64A45"
            stroke="#4D1E1C"
            stroke-width="1.15"
            stroke-linejoin="round"
          />
          <circle cx="3.5" cy="3.3" r="0.8" fill="#FF9E99" opacity="0.85" />
        </g>
      </g>

      <g class="cat-ear-left">
        <path d="M55 46 C53 33 57 22 63 21 C68 20 75 29 79 39 Z" fill="url(#kuroPlushEar)" />
      </g>
      <g class="cat-ear-right">
        <path d="M117 46 C119 33 115 22 109 21 C104 20 97 29 93 39 Z" fill="url(#kuroPlushEar)" />
      </g>

      <path
        d="M51 64 C47 45 58 31 86 31 C114 31 125 45 121 64 C119 73 114 78 112 83 L60 83 C58 78 53 73 51 64 Z"
        fill="url(#kuroPlushHead)"
      />
      <ellipse class="cat-blush" cx="66" cy="65.5" rx="9" ry="5.2" fill="url(#kuroPinkBlush)" />
      <ellipse class="cat-blush" cx="106" cy="65.5" rx="9" ry="5.2" fill="url(#kuroPinkBlush)" />

      <!-- Open Lime-Green Eyes -->
      <g class="cat-eyes-open">
        <circle cx="71.5" cy="56.5" r="10.2" fill="url(#kuroLimeIris)" />
        <g
          class="cat-pupil-group"
          :style="{ transform: `translate(${pupilOffset.x}px, ${pupilOffset.y}px)` }"
        >
          <circle cx="71.8" cy="56.6" r="6.8" fill="#0B0B0D" />
          <circle cx="69.2" cy="54.2" r="2.25" fill="#FFFFFF" />
          <circle cx="74.2" cy="58.9" r="1.05" fill="#FFFFFF" opacity="0.92" />
        </g>

        <circle cx="100.5" cy="56.5" r="10.2" fill="url(#kuroLimeIris)" />
        <g
          class="cat-pupil-group"
          :style="{ transform: `translate(${pupilOffset.x}px, ${pupilOffset.y}px)` }"
        >
          <circle cx="100.2" cy="56.6" r="6.8" fill="#0B0B0D" />
          <circle cx="97.6" cy="54.2" r="2.25" fill="#FFFFFF" />
          <circle cx="102.6" cy="58.9" r="1.05" fill="#FFFFFF" opacity="0.92" />
        </g>
      </g>

      <!-- Happy Squint Eyes -->
      <g class="cat-eyes-squint">
        <path d="M62.5 57.5 Q71.5 59.8 80.5 57.2" stroke="#C4EC27" stroke-width="3.2" stroke-linecap="round" fill="none" />
        <path d="M91.5 57.2 Q100.5 59.8 109.5 57.5" stroke="#C4EC27" stroke-width="3.2" stroke-linecap="round" fill="none" />
      </g>

      <!-- Squeezed > < Eyes (idle-blep) -->
      <g class="cat-eyes-squeeze">
        <path d="M64.5 52.5 L77.5 57.5 L64.5 62" stroke="#C4EC27" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round" fill="none" />
        <path d="M107.5 52.5 L94.5 57.5 L107.5 62" stroke="#C4EC27" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round" fill="none" />
      </g>

      <!-- Blep Tongue (idle-blep) -->
      <g class="cat-blep-tongue">
        <path d="M82.8 68.1 C82.8 71.6 84.2 73.2 86 73.2 C87.8 73.2 89.2 71.6 89.2 68.1 Z" fill="#F59AA8" />
        <path d="M86 68.8 L86 70.9" stroke="#DB7A8A" stroke-width="0.85" stroke-linecap="round" opacity="0.62" />
      </g>

      <!-- Delicate Whiskers -->
      <g class="cat-whiskers" stroke="#E5E4E0" stroke-width="0.95" stroke-linecap="round" opacity="0.72">
        <line x1="56" y1="63" x2="43.5" y2="62.2" />
        <line x1="56" y1="66" x2="43.5" y2="66.2" />
        <line x1="56.5" y1="69" x2="44.5" y2="70.2" />
        <line x1="116" y1="63" x2="128.5" y2="62.2" />
        <line x1="116" y1="66" x2="128.5" y2="66.2" />
        <line x1="115.5" y1="69" x2="127.5" y2="70.2" />
      </g>
      </g>
    </g>

    <!-- Sleepy Zzz (idle-nap) -->
    <g class="cat-zzz-group" aria-hidden="true">
      <text
        class="cat-zzz cat-zzz-1"
        x="116"
        y="34"
        fill="#7D7465"
        font-size="9"
        font-weight="700"
      >z</text>
      <text
        class="cat-zzz cat-zzz-2"
        x="124"
        y="24"
        fill="#7D7465"
        font-size="11"
        font-weight="700"
      >z</text>
      <text
        class="cat-zzz cat-zzz-3"
        x="133"
        y="14"
        fill="#7D7465"
        font-size="13"
        font-weight="700"
      >Z</text>
    </g>

    <!-- Kraft Cardboard Box -->
    <g class="cat-box-group">
      <path d="M31 84 L143 84 L146 138 L28 138 Z" fill="url(#kuroKraftFront)" />
      <path d="M27 83 C27 80 29 79 32 79 L142 79 C145 79 147 80 147 83 L144 92 L30 92 Z" fill="url(#kuroKraftFlap)" />
      <path d="M30 92 L144 92" stroke="#9C6D3B" stroke-width="1.3" opacity="0.55" />
      <path d="M48 118 L54 111 L58 118" stroke="#9C6D3B" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" opacity="0.35" />
    </g>

    <!-- Paws on Box Edge -->
    <g>
      <g class="cat-paw-left">
        <ellipse class="cat-paw-shadow" cx="64" cy="85.5" rx="11" ry="4.5" fill="#6E4A24" opacity="0.28" />
        <ellipse cx="64" cy="81.5" rx="10.5" ry="7.4" transform="rotate(-7 64 81.5)" fill="url(#kuroPlushPaw)" />
      </g>
      <g class="cat-paw-right">
        <ellipse class="cat-paw-shadow" cx="108" cy="85.5" rx="11" ry="4.5" fill="#6E4A24" opacity="0.28" />
        <ellipse cx="108" cy="81.5" rx="10.5" ry="7.4" transform="rotate(7 108 81.5)" fill="url(#kuroPlushPaw)" />
      </g>
    </g>

    <!-- Terracotta Yarn Ball -->
    <g transform="translate(18, 114)">
      <ellipse cx="1" cy="14" rx="13" ry="3.4" fill="#6B4D2E" opacity="0.22" />
      <g class="cat-yarn-ball">
        <path d="M-9 10 C-17 12 -21 8 -18 4 C-16 1.5 -12 3 -14 6" stroke="#B64E3B" stroke-width="2" stroke-linecap="round" fill="none" />
        <circle cx="0" cy="0" r="13.5" fill="#C85B46" />
        <circle cx="-3.5" cy="-3.5" r="7.5" fill="#DF7964" opacity="0.45" />
        <path d="M-10 8 A13.5 13.5 0 0 0 12 -5 A14 14 0 0 1 -10 8 Z" fill="#9A3D2C" opacity="0.42" />
        <path d="M-11 -4 C-4 -10 5 -9 11 -3" stroke="#9B3E2D" stroke-width="1.35" stroke-linecap="round" fill="none" opacity="0.8" />
        <path d="M-12 2 C-4 -4 6 -3 12 3" stroke="#9B3E2D" stroke-width="1.35" stroke-linecap="round" fill="none" opacity="0.8" />
        <path d="M-9 8 C-2 3 6 4 10 8" stroke="#9B3E2D" stroke-width="1.3" stroke-linecap="round" fill="none" opacity="0.75" />
        <path d="M-5 -12 C-9 -3 -7 6 -1 12" stroke="#E8937E" stroke-width="1.25" stroke-linecap="round" fill="none" opacity="0.75" />
        <path d="M2 -13 C-2 -4 0 5 6 11" stroke="#9B3E2D" stroke-width="1.35" stroke-linecap="round" fill="none" opacity="0.75" />
        <path d="M8 -10 C5 -2 6 4 10 8" stroke="#E8937E" stroke-width="1.15" stroke-linecap="round" fill="none" opacity="0.65" />
        <circle cx="0" cy="0" r="13.5" stroke="#8C3626" stroke-width="0.9" opacity="0.45" />
      </g>
    </g>
  </svg>
</template>

<style scoped>
.cat-speech-bubble {
  transform-origin: calc(100% - 48px) 100%;
}

.cat-bubble-enter-active {
  transition:
    opacity 0.24s ease-out,
    transform 0.3s cubic-bezier(0.22, 1.35, 0.36, 1);
}

.cat-bubble-leave-active {
  transition:
    opacity 0.2s ease-in,
    transform 0.2s ease-in;
}

.cat-bubble-enter-from {
  opacity: 0;
  transform: translateY(6px) scale(0.86);
}

.cat-bubble-leave-to {
  opacity: 0;
  transform: translateY(3px) scale(0.94);
}

.cat-bubble-text {
  animation: catBubbleTextPop 0.24s cubic-bezier(0.22, 1.35, 0.36, 1);
}

@keyframes catBubbleTextPop {
  0% {
    opacity: 0.35;
    transform: translateY(2px) scale(0.97);
  }
  100% {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

/* Idle Action Layers (pixel transform-origin for WKWebView compatibility) */
.cat-head-stage {
  transform-origin: 86px 78px;
}

.cat-eyes-squeeze {
  opacity: 0;
}

.cat-blep-tongue {
  opacity: 0;
  transform-origin: 86px 68.5px;
}

.cat-whiskers {
  transform-origin: 86px 66px;
}

.cat-box-group {
  transform-origin: 86px 110px;
}

.cat-paw-left {
  transform-origin: 64px 82px;
}

.cat-paw-right {
  transform-origin: 108px 82px;
}

.cat-yarn-ball {
  transform-origin: 0px 0px;
}

.cat-zzz {
  opacity: 0;
  font-family: var(--font-display);
}

.cat-zzz-1 {
  transform-origin: 116px 34px;
}

.cat-zzz-2 {
  transform-origin: 124px 24px;
}

.cat-zzz-3 {
  transform-origin: 133px 14px;
}

/* 1. Peek into cardboard box (3.2s) */
.cat-svg.idle-peek .cat-head-stage {
  animation: catIdlePeekHead 3.2s cubic-bezier(0.36, 0.08, 0.25, 1) both;
}

.cat-svg.idle-peek .cat-paw-left {
  animation: catIdlePeekPaw 3.2s ease-in-out both;
}

.cat-svg.idle-peek .cat-paw-right {
  animation: catIdlePeekPaw 3.2s ease-in-out 0.06s both;
}

.cat-svg.idle-peek .cat-tail {
  animation: catIdlePeekTail 0.65s ease-in-out infinite;
}

@keyframes catIdlePeekHead {
  0%,
  100% {
    transform: translateY(0px) rotate(0deg);
  }
  18% {
    transform: translateY(25px) rotate(0deg);
  }
  38% {
    transform: translateY(25px) rotate(0deg);
  }
  52% {
    transform: translateY(10px) rotate(-3deg);
  }
  68% {
    transform: translateY(10px) rotate(-2deg);
  }
  80% {
    transform: translateY(-4px) rotate(1.5deg);
  }
  90% {
    transform: translateY(1px) rotate(0deg);
  }
}

@keyframes catIdlePeekPaw {
  0%,
  100% {
    transform: translateY(0px);
  }
  20%,
  65% {
    transform: translateY(1.8px);
  }
  80% {
    transform: translateY(-1.2px);
  }
}

@keyframes catIdlePeekTail {
  0%,
  100% {
    transform: rotate(0deg);
  }
  50% {
    transform: rotate(7deg);
  }
}

/* 2. Curious head tilt + yarn roll (2.8s) */
.cat-svg.idle-tilt .cat-head-stage {
  animation: catIdleTiltHead 2.8s ease-in-out both;
}

.cat-svg.idle-tilt .cat-ear-left {
  animation: catIdleTiltEarLeft 2.8s ease-in-out both;
}

.cat-svg.idle-tilt .cat-whiskers {
  animation: catIdleTiltWhiskers 2.8s ease-in-out both;
}

.cat-svg.idle-tilt .cat-yarn-ball {
  animation: catIdleTiltYarn 2.8s ease-in-out both;
}

@keyframes catIdleTiltHead {
  0%,
  100% {
    transform: rotate(0deg);
  }
  18%,
  42% {
    transform: rotate(-11deg);
  }
  60%,
  82% {
    transform: rotate(9deg);
  }
}

@keyframes catIdleTiltEarLeft {
  0%,
  100% {
    transform: rotate(0deg);
  }
  20%,
  40% {
    transform: rotate(-10deg);
  }
  65% {
    transform: rotate(4deg);
  }
}

@keyframes catIdleTiltWhiskers {
  0%,
  18%,
  46%,
  64%,
  100% {
    transform: rotate(0deg);
  }
  24% {
    transform: rotate(-4deg);
  }
  30% {
    transform: rotate(3deg);
  }
  36% {
    transform: rotate(-2deg);
  }
  70% {
    transform: rotate(3.5deg);
  }
  76% {
    transform: rotate(-2deg);
  }
}

@keyframes catIdleTiltYarn {
  0%,
  100% {
    transform: translateX(0px) rotate(0deg);
  }
  30%,
  48% {
    transform: translateX(-6px) rotate(-28deg);
  }
  76% {
    transform: translateX(1.5px) rotate(6deg);
  }
}

/* 3. Kneading paws on box edge (2.6s) */
.cat-svg.idle-knead .cat-paw-left {
  animation: catIdleKneadLeft 2.6s ease-in-out both;
}

.cat-svg.idle-knead .cat-paw-right {
  animation: catIdleKneadRight 2.6s ease-in-out both;
}

.cat-svg.idle-knead .cat-paw-left .cat-paw-shadow {
  animation: catIdleKneadShadowLeft 2.6s ease-in-out both;
}

.cat-svg.idle-knead .cat-paw-right .cat-paw-shadow {
  animation: catIdleKneadShadowRight 2.6s ease-in-out both;
}

.cat-svg.idle-knead .cat-head-stage {
  animation: catIdleKneadHead 2.6s ease-in-out both;
}

.cat-svg.idle-knead .cat-box-group {
  animation: catIdleKneadBox 2.6s ease-in-out both;
}

@keyframes catIdleKneadLeft {
  0%,
  22%,
  36%,
  56%,
  70%,
  90%,
  100% {
    transform: translateY(0px);
  }
  12%,
  46%,
  80% {
    transform: translateY(-6px);
  }
}

@keyframes catIdleKneadRight {
  0%,
  14%,
  38%,
  48%,
  72%,
  82%,
  100% {
    transform: translateY(0px);
  }
  28%,
  62%,
  92% {
    transform: translateY(-6px);
  }
}

@keyframes catIdleKneadShadowLeft {
  0%,
  22%,
  36%,
  56%,
  70%,
  90%,
  100% {
    opacity: 0.28;
  }
  12%,
  46%,
  80% {
    opacity: 0.08;
  }
}

@keyframes catIdleKneadShadowRight {
  0%,
  14%,
  38%,
  48%,
  72%,
  82%,
  100% {
    opacity: 0.28;
  }
  28%,
  62%,
  92% {
    opacity: 0.08;
  }
}

@keyframes catIdleKneadHead {
  0%,
  100% {
    transform: translateY(0px) rotate(0deg);
  }
  14%,
  46%,
  80% {
    transform: translateY(1.2px) rotate(-2.8deg);
  }
  30%,
  62%,
  92% {
    transform: translateY(1.2px) rotate(2.8deg);
  }
}

@keyframes catIdleKneadBox {
  0%,
  100% {
    transform: translateY(0px);
  }
  22%,
  38%,
  56%,
  72%,
  88% {
    transform: translateY(1px);
  }
}

/* 4. Lucky cat wave (2.6s) */
.cat-svg.idle-wave .cat-paw-left {
  animation: catIdleWavePaw 2.6s ease-in-out both;
}

.cat-svg.idle-wave .cat-paw-left .cat-paw-shadow {
  animation: catIdleWaveShadow 2.6s ease-in-out both;
}

.cat-svg.idle-wave .cat-head-stage {
  animation: catIdleWaveHead 2.6s ease-in-out both;
}

.cat-svg.idle-wave .cat-tail {
  animation: catIdleWaveTail 0.72s ease-in-out infinite;
}

@keyframes catIdleWavePaw {
  0%,
  100% {
    transform: translate(0px, 0px) rotate(0deg);
  }
  18% {
    transform: translate(-3px, -15px) rotate(-26deg);
  }
  30% {
    transform: translate(-5px, -17px) rotate(-36deg);
  }
  44% {
    transform: translate(-1px, -14px) rotate(-14deg);
  }
  58% {
    transform: translate(-5px, -17px) rotate(-36deg);
  }
  72% {
    transform: translate(-1px, -14px) rotate(-14deg);
  }
  84% {
    transform: translate(-3px, -12px) rotate(-20deg);
  }
}

@keyframes catIdleWaveShadow {
  0%,
  100% {
    opacity: 0.28;
  }
  16%,
  84% {
    opacity: 0;
  }
}

@keyframes catIdleWaveHead {
  0%,
  100% {
    transform: rotate(0deg);
  }
  18%,
  82% {
    transform: rotate(5deg);
  }
}

@keyframes catIdleWaveTail {
  0%,
  100% {
    transform: rotate(-2deg);
  }
  50% {
    transform: rotate(15deg);
  }
}

/* 5. Playful blep tongue (3.2s) */
.cat-svg.idle-blep .cat-head-stage {
  animation: catIdleBlepHead 3.2s ease-in-out both;
}

.cat-svg.idle-blep .cat-eyes-open {
  animation: catIdleBlepEyesOpen 3.2s linear both;
}

.cat-svg.idle-blep .cat-eyes-squint {
  animation: none;
  opacity: 0;
}

.cat-svg.idle-blep .cat-eyes-squeeze {
  animation: catIdleBlepEyesSqueeze 3.2s linear both;
}

.cat-svg.idle-blep .cat-ear-left {
  animation: catIdleBlepEarLeft 3.2s ease-in-out both;
}

.cat-svg.idle-blep .cat-ear-right {
  animation: catIdleBlepEarRight 3.2s ease-in-out both;
}

.cat-svg.idle-blep .cat-whiskers {
  animation: catIdleBlepWhiskers 3.2s ease-in-out both;
}

.cat-svg.idle-blep .cat-blush {
  animation: catIdleBlepBlush 3.2s ease-in-out both;
}

.cat-svg.idle-blep .cat-blep-tongue {
  animation: catIdleBlepTongue 3.2s cubic-bezier(0.3, 0.08, 0.22, 1) both;
}

@keyframes catIdleBlepHead {
  0%,
  10%,
  88%,
  100% {
    transform: translateY(0px) rotate(0deg) scale(1, 1);
  }
  24% {
    transform: translateY(-1.8px) rotate(-2deg) scale(1.01, 1.01);
  }
  38%,
  54% {
    transform: translateY(-4px) rotate(-2.8deg) scale(1.02, 0.988);
  }
  68% {
    transform: translateY(1px) rotate(1.8deg) scale(1, 1);
  }
  74% {
    transform: translateY(0px) rotate(-3.5deg);
  }
  80% {
    transform: translateY(0px) rotate(3deg);
  }
}

@keyframes catIdleBlepEyesOpen {
  0%,
  12%,
  72%,
  100% {
    opacity: 1;
  }
  17%,
  66% {
    opacity: 0;
  }
}

@keyframes catIdleBlepEyesSqueeze {
  0%,
  12%,
  72%,
  100% {
    opacity: 0;
  }
  17%,
  66% {
    opacity: 1;
  }
}

@keyframes catIdleBlepEarLeft {
  0%,
  12%,
  76%,
  100% {
    transform: rotate(0deg);
  }
  32%,
  56% {
    transform: rotate(-19deg);
  }
}

@keyframes catIdleBlepEarRight {
  0%,
  12%,
  76%,
  100% {
    transform: rotate(0deg);
  }
  32%,
  56% {
    transform: rotate(19deg);
  }
}

@keyframes catIdleBlepWhiskers {
  0%,
  18%,
  68%,
  100% {
    transform: scaleX(1) translateY(0px);
  }
  38%,
  54% {
    transform: scaleX(1.05) translateY(-1.2px);
  }
}

@keyframes catIdleBlepBlush {
  0%,
  14%,
  74%,
  100% {
    opacity: 0.62;
  }
  34%,
  58% {
    opacity: 1;
  }
}

@keyframes catIdleBlepTongue {
  0%,
  18%,
  74%,
  100% {
    opacity: 0;
    transform: translateY(-2.2px) scale(0.55, 0.35);
  }
  30%,
  54% {
    opacity: 1;
    transform: translateY(0px) scale(1, 1);
  }
  62% {
    opacity: 1;
    transform: translateY(-0.6px) scale(0.88, 0.78);
  }
  70% {
    opacity: 0;
    transform: translateY(-2.5px) scale(0.45, 0.25);
  }
}

/* 6. Little nap with Zzz (3.6s) */
.cat-svg.idle-nap .cat-head-stage {
  animation: catIdleNapHead 3.6s ease-in-out both;
}

.cat-svg.idle-nap .cat-eyes-open {
  animation: catIdleNapEyesOpen 3.6s linear both;
}

.cat-svg.idle-nap .cat-eyes-squint {
  animation: catIdleNapEyesSquint 3.6s linear both;
}

.cat-svg.idle-nap .cat-zzz-1 {
  animation: catIdleZzzFloat 2.0s ease-out 0.35s both;
}

.cat-svg.idle-nap .cat-zzz-2 {
  animation: catIdleZzzFloat 2.0s ease-out 0.85s both;
}

.cat-svg.idle-nap .cat-zzz-3 {
  animation: catIdleZzzFloat 2.0s ease-out 1.35s both;
}

@keyframes catIdleNapHead {
  0%,
  100% {
    transform: translateY(0px) rotate(0deg);
  }
  26% {
    transform: translateY(4px) rotate(4deg);
  }
  40% {
    transform: translateY(2.2px) rotate(2deg);
  }
  62% {
    transform: translateY(7.5px) rotate(8.5deg);
  }
  74% {
    transform: translateY(6.8px) rotate(8deg);
  }
  82% {
    transform: translateY(-3px) rotate(-2deg);
  }
  91% {
    transform: translateY(0.8px) rotate(0.5deg);
  }
}

@keyframes catIdleNapEyesOpen {
  0%,
  8%,
  82%,
  100% {
    opacity: 1;
  }
  12%,
  79% {
    opacity: 0;
  }
}

@keyframes catIdleNapEyesSquint {
  0%,
  8%,
  82%,
  100% {
    opacity: 0;
  }
  12%,
  79% {
    opacity: 1;
  }
}

@keyframes catIdleZzzFloat {
  0% {
    opacity: 0;
    transform: translate(0px, 4px) scale(0.75);
  }
  25% {
    opacity: 0.9;
    transform: translate(2px, -2px) scale(1);
  }
  75% {
    opacity: 0.65;
    transform: translate(5px, -10px) scale(1.06);
  }
  100% {
    opacity: 0;
    transform: translate(8px, -16px) scale(1.1);
  }
}
</style>
