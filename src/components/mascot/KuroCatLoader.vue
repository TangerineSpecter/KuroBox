<script setup lang="ts">
withDefaults(
  defineProps<{
    size?: "sm" | "lg";
    compact?: boolean;
    label?: string;
  }>(),
  {
    size: "sm",
    compact: false,
    label: "加载中…"
  }
);
</script>

<template>
  <div
    class="pointer-events-none inline-flex flex-col items-center justify-center select-none"
    :class="compact ? '' : size === 'lg' ? 'gap-2' : 'gap-1'"
    aria-hidden="true"
  >
    <svg
      v-if="compact"
      class="kuro-loader-paw-compact"
      width="14"
      height="14"
      viewBox="0 0 16 16"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <circle cx="4.2" cy="5.6" r="1.35" fill="#D6B86C" />
      <circle cx="8" cy="4.1" r="1.45" fill="#D6B86C" />
      <circle cx="11.8" cy="5.6" r="1.35" fill="#D6B86C" />
      <path
        d="M4.6 10.6 C4.6 8.8 6.1 7.7 8 7.7 C9.9 7.7 11.4 8.8 11.4 10.6 C11.4 12.1 10.1 12.9 8 12.9 C5.9 12.9 4.6 12.1 4.6 10.6 Z"
        fill="#D6B86C"
      />
    </svg>

    <template v-else>
      <svg
        :width="size === 'lg' ? 60 : 42"
        :height="size === 'lg' ? 42 : 30"
        viewBox="0 0 48 34"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <g class="kuro-loader-head">
          <g class="kuro-loader-ear-l">
            <path
              d="M11 16 C10 9.5 11.5 4.2 14.4 3.8 C16.6 3.5 19.2 7.5 21 12 Z"
              fill="#171614"
              stroke="#585144"
              stroke-width="1"
              stroke-linejoin="round"
            />
          </g>
          <g class="kuro-loader-ear-r">
            <path
              d="M37 16 C38 9.5 36.5 4.2 33.6 3.8 C31.4 3.5 28.8 7.5 27 12 Z"
              fill="#171614"
              stroke="#585144"
              stroke-width="1"
              stroke-linejoin="round"
            />
          </g>

          <path
            d="M9.5 21.5 C8.2 13.8 13.2 8.2 24 8.2 C34.8 8.2 39.8 13.8 38.5 21.5 C37.8 25.4 35.8 28 34.4 29.2 L13.6 29.2 C12.2 28 10.2 25.4 9.5 21.5 Z"
            fill="#171614"
            stroke="#585144"
            stroke-width="1"
          />

          <ellipse cx="15" cy="22.4" rx="2.9" ry="1.6" fill="#E68B98" opacity="0.48" />
          <ellipse cx="33" cy="22.4" rx="2.9" ry="1.6" fill="#E68B98" opacity="0.48" />

          <g class="kuro-loader-eyes">
            <circle cx="18.2" cy="18.5" r="3.4" fill="#C6EE2A" />
            <g class="kuro-loader-pupils">
              <circle cx="18.3" cy="18.5" r="2.05" fill="#0B0B0D" />
              <circle cx="17.5" cy="17.6" r="0.72" fill="#FFFFFF" />
            </g>

            <circle cx="29.8" cy="18.5" r="3.4" fill="#C6EE2A" />
            <g class="kuro-loader-pupils">
              <circle cx="29.7" cy="18.5" r="2.05" fill="#0B0B0D" />
              <circle cx="28.9" cy="17.6" r="0.72" fill="#FFFFFF" />
            </g>
          </g>

          <g stroke="#CFC7B5" stroke-width="0.7" stroke-linecap="round" opacity="0.62">
            <line x1="11.4" y1="21.2" x2="6.2" y2="20.7" />
            <line x1="11.4" y1="23.2" x2="6.5" y2="23.5" />
            <line x1="36.6" y1="21.2" x2="41.8" y2="20.7" />
            <line x1="36.6" y1="23.2" x2="41.5" y2="23.5" />
          </g>
        </g>

        <line
          x1="4"
          y1="29.4"
          x2="44"
          y2="29.4"
          stroke="#D6B86C"
          stroke-width="1.35"
          stroke-linecap="round"
          opacity="0.45"
        />

        <ellipse
          cx="15.8"
          cy="29.2"
          rx="3.7"
          ry="2.5"
          transform="rotate(-7 15.8 29.2)"
          fill="#1D1C19"
          stroke="#585144"
          stroke-width="0.95"
        />
        <ellipse
          cx="32.2"
          cy="29.2"
          rx="3.7"
          ry="2.5"
          transform="rotate(7 32.2 29.2)"
          fill="#1D1C19"
          stroke="#585144"
          stroke-width="0.95"
        />
      </svg>

      <div
        class="inline-flex items-center gap-1.5 rounded-full bg-black/25 px-2.5 py-0.5 backdrop-blur-[2px]"
        :class="size === 'lg' ? 'text-xs text-[#CFC7B5]' : 'text-[11px] font-medium text-[#CFC7B5]/85'"
      >
        <span class="inline-flex items-center gap-1">
          <svg
            v-for="(tilt, idx) in [-12, 6, -8]"
            :key="idx"
            class="kuro-loader-paw-step"
            :style="{
              animationDelay: `${idx * 0.22}s`,
              '--paw-tilt': `${tilt}deg`
            }"
            width="9"
            height="9"
            viewBox="0 0 16 16"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
          >
            <circle cx="4.2" cy="5.6" r="1.45" fill="#D6B86C" />
            <circle cx="8" cy="4.1" r="1.55" fill="#D6B86C" />
            <circle cx="11.8" cy="5.6" r="1.45" fill="#D6B86C" />
            <path
              d="M4.6 10.6 C4.6 8.8 6.1 7.7 8 7.7 C9.9 7.7 11.4 8.8 11.4 10.6 C11.4 12.1 10.1 12.9 8 12.9 C5.9 12.9 4.6 12.1 4.6 10.6 Z"
              fill="#D6B86C"
            />
          </svg>
        </span>
        <span>{{ label }}</span>
      </div>
    </template>
  </div>
</template>

<style scoped>
.kuro-loader-head {
  transform-box: fill-box;
  transform-origin: center bottom;
  animation: kuroLoaderBob 2.2s ease-in-out infinite;
}

.kuro-loader-ear-l {
  transform-box: fill-box;
  transform-origin: 70% 85%;
  animation: kuroLoaderEarL 3.4s ease-in-out infinite;
}

.kuro-loader-ear-r {
  transform-box: fill-box;
  transform-origin: 30% 85%;
  animation: kuroLoaderEarR 3.8s ease-in-out infinite;
}

.kuro-loader-eyes {
  transform-box: fill-box;
  transform-origin: center center;
  animation: kuroLoaderBlink 4.2s ease-in-out infinite;
}

.kuro-loader-pupils {
  transform-box: fill-box;
  transform-origin: center center;
  animation: kuroLoaderPeek 3.6s ease-in-out infinite;
}

.kuro-loader-paw-step {
  opacity: 0.28;
  transform: rotate(var(--paw-tilt, 0deg)) translateY(0) scale(0.92);
  animation: kuroLoaderPawStep 1.32s ease-in-out infinite;
}

.kuro-loader-paw-compact {
  opacity: 0.32;
  animation: kuroLoaderPawCompact 1.8s ease-in-out infinite;
}

@keyframes kuroLoaderBob {
  0%,
  100% {
    transform: translateY(0);
  }
  50% {
    transform: translateY(-1.8px);
  }
}

@keyframes kuroLoaderEarL {
  0%,
  74%,
  100% {
    transform: rotate(0deg);
  }
  80% {
    transform: rotate(-6deg);
  }
  86% {
    transform: rotate(2deg);
  }
  92% {
    transform: rotate(-4deg);
  }
}

@keyframes kuroLoaderEarR {
  0%,
  66%,
  100% {
    transform: rotate(0deg);
  }
  72% {
    transform: rotate(6deg);
  }
  78% {
    transform: rotate(-2deg);
  }
}

@keyframes kuroLoaderBlink {
  0%,
  84%,
  96%,
  100% {
    transform: scaleY(1);
  }
  89%,
  91% {
    transform: scaleY(0.12);
  }
}

@keyframes kuroLoaderPeek {
  0%,
  20%,
  100% {
    transform: translateX(0);
  }
  35%,
  48% {
    transform: translateX(-0.75px);
  }
  65%,
  78% {
    transform: translateX(0.75px);
  }
}

@keyframes kuroLoaderPawStep {
  0%,
  65%,
  100% {
    opacity: 0.28;
    transform: rotate(var(--paw-tilt, 0deg)) translateY(0) scale(0.9);
  }
  30% {
    opacity: 0.95;
    transform: rotate(var(--paw-tilt, 0deg)) translateY(-1.6px) scale(1.06);
  }
}

@keyframes kuroLoaderPawCompact {
  0%,
  100% {
    opacity: 0.28;
    transform: scale(0.92);
  }
  50% {
    opacity: 0.72;
    transform: scale(1.04);
  }
}

@media (prefers-reduced-motion: reduce) {
  .kuro-loader-head,
  .kuro-loader-ear-l,
  .kuro-loader-ear-r,
  .kuro-loader-eyes,
  .kuro-loader-pupils,
  .kuro-loader-paw-step,
  .kuro-loader-paw-compact {
    animation: none;
  }

  .kuro-loader-paw-step {
    opacity: 0.72;
    transform: rotate(var(--paw-tilt, 0deg));
  }

  .kuro-loader-paw-compact {
    opacity: 0.56;
  }
}
</style>
