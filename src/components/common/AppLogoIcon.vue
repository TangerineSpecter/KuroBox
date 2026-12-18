<script setup lang="ts">
import { computed } from "vue";
import {
  buildAppIconInnerMarkup,
  DEFAULT_APP_ICON,
  DEFAULT_APP_ICON_BACKDROP
} from "@/components/common/appIcons";
import type { AppIconBackdropKey, AppIconKey } from "@/types/media";

let instanceSeq = 0;

const props = withDefaults(
  defineProps<{
    icon?: AppIconKey;
    backdrop?: AppIconBackdropKey;
    size?: number;
  }>(),
  {
    icon: DEFAULT_APP_ICON,
    backdrop: DEFAULT_APP_ICON_BACKDROP,
    size: 38
  }
);

const uid = `kuro-logo-${++instanceSeq}`;

const innerMarkup = computed(() => buildAppIconInnerMarkup(props.icon, uid, props.backdrop));
</script>

<template>
  <svg
    :width="props.size"
    :height="props.size"
    viewBox="0 0 120 120"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
    v-html="innerMarkup"
  ></svg>
</template>
