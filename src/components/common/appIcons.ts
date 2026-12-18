import type { AppIconBackdropKey, AppIconKey } from "@/types/media";

export interface AppIconOption {
  key: AppIconKey;
  name: string;
  shortName: string;
}

export interface AppIconBackdropOption {
  key: AppIconBackdropKey;
  name: string;
  stops: Array<{ offset: string; color: string }>;
  shadow: string;
  border?: string;
  cardStroke?: string;
  lightCheck: boolean;
}

export const DEFAULT_APP_ICON: AppIconKey = "polaroid-mist";
export const DEFAULT_APP_ICON_BACKDROP: AppIconBackdropKey = "apricot";

export const APP_ICON_OPTIONS: AppIconOption[] = [
  {
    key: "polaroid-mist",
    name: "浅雾蓝拍立得",
    shortName: "浅雾蓝"
  },
  {
    key: "polaroid-ivory",
    name: "暖米纸拍立得",
    shortName: "暖米纸"
  },
  {
    key: "polaroid-gold",
    name: "暖金晴空拍立得",
    shortName: "暖金晴空"
  },
  {
    key: "viewfinder-paper",
    name: "暖纸取景黑猫",
    shortName: "暖纸取景"
  }
];

export const APP_ICON_BACKDROP_OPTIONS: AppIconBackdropOption[] = [
  {
    key: "apricot",
    name: "奶杏蜜桃",
    stops: [
      { offset: "0%", color: "#F0B98C" },
      { offset: "100%", color: "#D98C62" }
    ],
    shadow: "#6E381C",
    lightCheck: true
  },
  {
    key: "cerulean",
    name: "海盐晴空蓝",
    stops: [
      { offset: "0%", color: "#7AAEC8" },
      { offset: "100%", color: "#5285A6" }
    ],
    shadow: "#1F4157",
    lightCheck: true
  },
  {
    key: "rose",
    name: "柔雾粉珊瑚",
    stops: [
      { offset: "0%", color: "#DF9A92" },
      { offset: "100%", color: "#BE716A" }
    ],
    shadow: "#5E2B27",
    lightCheck: true
  },
  {
    key: "celadon",
    name: "湖光青瓷",
    stops: [
      { offset: "0%", color: "#6EAFA7" },
      { offset: "100%", color: "#498A84" }
    ],
    shadow: "#1B4541",
    lightCheck: true
  },
  {
    key: "buttercream",
    name: "奶油鹅黄",
    stops: [
      { offset: "0%", color: "#F2DA8A" },
      { offset: "100%", color: "#E0BE58" }
    ],
    shadow: "#6E5616",
    lightCheck: false
  },
  {
    key: "lavender",
    name: "熏衣草雾紫",
    stops: [
      { offset: "0%", color: "#9B95C4" },
      { offset: "100%", color: "#766FA3" }
    ],
    shadow: "#312C54",
    lightCheck: true
  },
  {
    key: "porcelain",
    name: "晨雾极简白",
    stops: [
      { offset: "0%", color: "#FDFBF6" },
      { offset: "100%", color: "#ECE4D3" }
    ],
    shadow: "#736853",
    border: "#D6CCB6",
    cardStroke: "#DDD4C0",
    lightCheck: false
  },
  {
    key: "sunset",
    name: "暮光日落霞",
    stops: [
      { offset: "0%", color: "#EBA684" },
      { offset: "52%", color: "#D47F7E" },
      { offset: "100%", color: "#7382A8" }
    ],
    shadow: "#3B2838",
    lightCheck: true
  }
];

export function normalizeAppIcon(value: unknown): AppIconKey {
  if (
    value === "polaroid-mist" ||
    value === "polaroid-ivory" ||
    value === "polaroid-gold" ||
    value === "viewfinder-paper"
  ) {
    return value;
  }
  return DEFAULT_APP_ICON;
}

export function normalizeAppIconBackdrop(value: unknown): AppIconBackdropKey {
  if (
    value === "apricot" ||
    value === "cerulean" ||
    value === "rose" ||
    value === "celadon" ||
    value === "buttercream" ||
    value === "lavender" ||
    value === "porcelain" ||
    value === "sunset"
  ) {
    return value;
  }
  return DEFAULT_APP_ICON_BACKDROP;
}

export function getBackdropOption(backdrop: AppIconBackdropKey): AppIconBackdropOption {
  const normalized = normalizeAppIconBackdrop(backdrop);
  return (
    APP_ICON_BACKDROP_OPTIONS.find((item) => item.key === normalized) ??
    APP_ICON_BACKDROP_OPTIONS[0]
  );
}

const SLEEK_CAT_03 = `
  <path d="M36 78 C36.5 64 38.5 55 41.5 41.5 C42.2 38.2 46 37.3 48.4 39.8 L54.2 46 C58 45 62 45 65.8 46 L71.6 39.8 C74 37.3 77.8 38.2 78.5 41.5 C81.5 55 83.5 64 84 78 Z" fill="#11100E" />
  <path d="M39 78 C39.5 65 41 56.5 43.2 45 L51 50.5 C56.5 48.8 63.5 48.8 69 50.5 L76.8 45 C79 56.5 80.5 65 81 78 Z" fill="#1B1A16" />
  <circle cx="51" cy="60.5" r="5.3" fill="#D0F03A" />
  <circle cx="51.2" cy="60.5" r="3.1" fill="#11100E" />
  <circle cx="49.7" cy="58.8" r="1.35" fill="#FFFFFF" />
  <circle cx="69" cy="60.5" r="5.3" fill="#D0F03A" />
  <circle cx="68.8" cy="60.5" r="3.1" fill="#11100E" />
  <circle cx="67.3" cy="58.8" r="1.35" fill="#FFFFFF" />
`;

function polaroidInner(
  uid: string,
  backdropKey: AppIconBackdropKey,
  topColor: string,
  bottomColor: string,
  sunCircle: string
): string {
  const backdrop = getBackdropOption(backdropKey);
  const stopTags = backdrop.stops
    .map((s) => `<stop offset="${s.offset}" stop-color="${s.color}" />`)
    .join("");
  const outerStroke = backdrop.border ? `stroke="${backdrop.border}" stroke-width="2.5"` : "";
  const cardStroke = backdrop.cardStroke ? `stroke="${backdrop.cardStroke}" stroke-width="1.2"` : "";

  return `
    <defs>
      <linearGradient id="${uid}-bg" x1="12" y1="8" x2="108" y2="112" gradientUnits="userSpaceOnUse">
        ${stopTags}
      </linearGradient>
      <linearGradient id="${uid}-win" x1="29" y1="25" x2="91" y2="78" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="${topColor}" />
        <stop offset="100%" stop-color="${bottomColor}" />
      </linearGradient>
      <filter id="${uid}-shadow" x="-15%" y="-15%" width="130%" height="130%">
        <feDropShadow dx="0" dy="4" stdDeviation="4" flood-color="${backdrop.shadow}" flood-opacity="0.26" />
      </filter>
      <clipPath id="${uid}-clip">
        <rect x="29" y="25" width="62" height="53" rx="5" />
      </clipPath>
    </defs>
    <rect x="4" y="4" width="112" height="112" rx="26" fill="url(#${uid}-bg)" ${outerStroke} />
    <g filter="url(#${uid}-shadow)">
      <rect x="23" y="19" width="74" height="82" rx="9" fill="#FCF9F2" ${cardStroke} />
    </g>
    <rect x="29" y="25" width="62" height="53" rx="5" fill="${bottomColor}" />
    <g clip-path="url(#${uid}-clip)">
      <rect x="29" y="25" width="62" height="53" fill="url(#${uid}-win)" />
      ${sunCircle}
      ${SLEEK_CAT_03}
    </g>
    <rect x="31" y="87" width="24" height="3.2" rx="1.6" fill="#D8CEB8" />
    <circle cx="85" cy="88.6" r="2.6" fill="#D6B86C" />
  `;
}

export function buildAppIconInnerMarkup(
  icon: AppIconKey,
  uid: string,
  backdrop: AppIconBackdropKey = DEFAULT_APP_ICON_BACKDROP
): string {
  switch (normalizeAppIcon(icon)) {
    case "polaroid-ivory":
      return polaroidInner(
        uid,
        backdrop,
        "#F8F2E4",
        "#EAE0C9",
        '<circle cx="77" cy="35" r="5" fill="#DFB85A" />'
      );
    case "polaroid-gold":
      return polaroidInner(
        uid,
        backdrop,
        "#FCF1CB",
        "#ECC76B",
        '<circle cx="77" cy="35" r="6" fill="#FFFDF5" opacity="0.72" />'
      );
    case "viewfinder-paper":
      return `
        <defs>
          <linearGradient id="${uid}-paper" x1="16" y1="8" x2="104" y2="112" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#FCF9F2" />
            <stop offset="100%" stop-color="#ECE3CE" />
          </linearGradient>
          <linearGradient id="${uid}-gold" x1="20" y1="20" x2="100" y2="100" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stop-color="#CCA650" />
            <stop offset="100%" stop-color="#A68232" />
          </linearGradient>
        </defs>
        <rect x="4" y="4" width="112" height="112" rx="26" fill="url(#${uid}-paper)" stroke="#D8CEB8" stroke-width="3" />
        <g stroke="url(#${uid}-gold)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" fill="none">
          <path d="M22 36 V25 C22 23.3 23.3 22 25 22 H36" />
          <path d="M84 22 H95 C96.7 22 98 23.3 98 25 V36" />
          <path d="M22 84 V95 C22 96.7 23.3 98 25 98 H36" />
          <path d="M84 98 H95 C96.7 98 98 96.7 98 95 V84" />
        </g>
        <path d="M56 22 H64" stroke="#B69344" stroke-width="1.8" stroke-linecap="round" opacity="0.65" />
        <circle cx="88" cy="32" r="3.6" fill="#A95140" />
        <path d="M27 87 H93" stroke="#C7B99D" stroke-width="2" stroke-linecap="round" />
        <g transform="translate(60, 87) scale(1.14) translate(-60, -78)">
          ${SLEEK_CAT_03}
        </g>
      `;
    case "polaroid-mist":
    default:
      return polaroidInner(
        uid,
        backdrop,
        "#EAF2F6",
        "#C6DCE6",
        '<circle cx="77" cy="35" r="5" fill="#E6C367" />'
      );
  }
}

export function buildAppIconSvgMarkup(
  icon: AppIconKey,
  uid = "favicon",
  backdrop: AppIconBackdropKey = DEFAULT_APP_ICON_BACKDROP
): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" fill="none">${buildAppIconInnerMarkup(icon, uid, backdrop)}</svg>`;
}

export function syncDocumentFavicon(
  icon: AppIconKey,
  backdrop: AppIconBackdropKey = DEFAULT_APP_ICON_BACKDROP
): void {
  if (typeof document === "undefined") return;
  let link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (!link) {
    link = document.createElement("link");
    link.rel = "icon";
    link.type = "image/svg+xml";
    document.head.appendChild(link);
  }
  const svg = buildAppIconSvgMarkup(icon, "kuro-fav", backdrop);
  link.href = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
