<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";

const svgRef = ref<SVGSVGElement | null>(null);
const pupilOffset = ref({ x: 0, y: 0 });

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

onMounted(() => {
  window.addEventListener("mousemove", handleMouseMove, { passive: true });
});

onBeforeUnmount(() => {
  window.removeEventListener("mousemove", handleMouseMove);
});
</script>

<template>
  <svg
    ref="svgRef"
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

      <!-- Delicate Whiskers -->
      <g stroke="#E5E4E0" stroke-width="0.95" stroke-linecap="round" opacity="0.72">
        <line x1="56" y1="63" x2="43.5" y2="62.2" />
        <line x1="56" y1="66" x2="43.5" y2="66.2" />
        <line x1="56.5" y1="69" x2="44.5" y2="70.2" />
        <line x1="116" y1="63" x2="128.5" y2="62.2" />
        <line x1="116" y1="66" x2="128.5" y2="66.2" />
        <line x1="115.5" y1="69" x2="127.5" y2="70.2" />
      </g>
    </g>

    <!-- Kraft Cardboard Box -->
    <g>
      <path d="M31 84 L143 84 L146 138 L28 138 Z" fill="url(#kuroKraftFront)" />
      <path d="M27 83 C27 80 29 79 32 79 L142 79 C145 79 147 80 147 83 L144 92 L30 92 Z" fill="url(#kuroKraftFlap)" />
      <path d="M30 92 L144 92" stroke="#9C6D3B" stroke-width="1.3" opacity="0.55" />
      <path d="M48 118 L54 111 L58 118" stroke="#9C6D3B" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" opacity="0.35" />
    </g>

    <!-- Paws on Box Edge -->
    <g>
      <ellipse cx="64" cy="85.5" rx="11" ry="4.5" fill="#6E4A24" opacity="0.28" />
      <ellipse cx="108" cy="85.5" rx="11" ry="4.5" fill="#6E4A24" opacity="0.28" />
      <ellipse cx="64" cy="81.5" rx="10.5" ry="7.4" transform="rotate(-7 64 81.5)" fill="url(#kuroPlushPaw)" />
      <ellipse cx="108" cy="81.5" rx="10.5" ry="7.4" transform="rotate(7 108 81.5)" fill="url(#kuroPlushPaw)" />
    </g>

    <!-- Terracotta Yarn Ball -->
    <g transform="translate(18, 114)">
      <ellipse cx="1" cy="14" rx="13" ry="3.4" fill="#6B4D2E" opacity="0.22" />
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
  </svg>
</template>
