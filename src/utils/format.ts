const MB = 1024 * 1024;
const GB = 1024 * MB;

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 MB";
  if (bytes >= GB) {
    const val = bytes / GB;
    return `${val >= 10 ? val.toFixed(1) : val.toFixed(2)} GB`;
  }
  if (bytes >= MB) {
    const val = bytes / MB;
    if (val >= 100) return `${Math.round(val)} MB`;
    return val % 1 === 0 ? `${val} MB` : `${val.toFixed(1)} MB`;
  }
  const kb = Math.max(1, Math.round(bytes / 1024));
  return `${kb} KB`;
}

export function formatDateTime(unixSec: number): string {
  if (!unixSec) return "未知日期";
  const d = new Date(unixSec * 1000);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const mm = String(d.getMinutes()).padStart(2, "0");
  return `${y}年${m}月${day}日 · ${hh}:${mm}`;
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  const total = Math.round(seconds);
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function formatTotalDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0 分钟";
  const totalMins = Math.round(seconds / 60);
  if (totalMins < 1) return "< 1 分钟";
  const hours = Math.floor(totalMins / 60);
  const mins = totalMins % 60;
  if (hours <= 0) return `${mins} 分钟`;
  if (mins === 0) return `${hours} 小时`;
  return `${hours} 小时 ${mins} 分`;
}

export function formatResolution(width: number, height: number): string {
  if (!width || !height) return "";
  return `${width}×${height}`;
}

export function photoKitStatusText(code: number): string {
  switch (code) {
    case 0:
      return "尚未请求授权";
    case 1:
      return "受系统限制";
    case 2:
      return "已拒绝（请在系统设置中开启）";
    case 3:
      return "已完全授权";
    case 4:
      return "已授权部分照片";
    default:
      return "浏览器预览模式";
  }
}

export function groupTypeLabel(type: string): string {
  switch (type) {
    case "exact":
      return "完全重复";
    case "cloud_dup":
      return "iCloud 重复";
    case "burst":
      return "连拍抓拍";
    case "raw_pair":
      return "RAW + JPG 双份";
    default:
      return "视觉相似";
  }
}

export function toHdThumbUrl(url: string): string {
  if (!url) return "";
  if (url.startsWith("thumb://") || url.includes("thumb.localhost")) {
    if (url.includes("size=hd")) return url;
    return url.includes("?") ? `${url}&size=hd` : `${url}?size=hd`;
  }
  return url;
}

export function buildDemoSceneSvgDataUri(scene: string, title: string): string {
  const scenes: Record<string, string> = {
    sunset: `<rect width="380" height="244" fill="url(#g)"/><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="#E6C39A"/><stop offset="55%" stop-color="#C97856"/><stop offset="100%" stop-color="#3E2E35"/></linearGradient></defs><circle cx="190" cy="126" r="42" fill="#FBE3B5" opacity="0.92"/><rect y="148" width="380" height="96" fill="#443239" opacity="0.82"/><ellipse cx="190" cy="166" rx="76" ry="7" fill="#F6C892" opacity="0.55"/>`,
    cat: `<rect width="380" height="244" fill="#D5C7B0"/><ellipse cx="190" cy="178" rx="95" ry="44" fill="#B59B79"/><circle cx="190" cy="122" r="46" fill="#232220"/><path d="M150 98 L158 64 L182 86 Z M230 98 L222 64 L198 86 Z" fill="#232220"/><circle cx="174" cy="118" r="9" fill="#C4EC27"/><circle cx="174" cy="118" r="5.5" fill="#0E0E10"/><circle cx="206" cy="118" r="9" fill="#C4EC27"/><circle cx="206" cy="118" r="5.5" fill="#0E0E10"/>`,
    shot: `<rect width="380" height="244" fill="#E6DEC9"/><rect x="86" y="24" width="208" height="196" rx="14" fill="#FCF9F2" stroke="#D5CBB5" stroke-width="2"/><rect x="108" y="48" width="110" height="14" rx="7" fill="#1E1D19" opacity="0.8"/><rect x="108" y="76" width="164" height="10" rx="5" fill="#C9BFA9"/><rect x="108" y="96" width="142" height="10" rx="5" fill="#C9BFA9"/><rect x="108" y="124" width="164" height="68" rx="10" fill="#EFE7D5"/>`,
    mountain: `<rect width="380" height="244" fill="#89A8B8"/><path d="M0 185 L105 88 L195 158 L272 76 L380 175 L380 244 L0 244 Z" fill="#3C586E"/><path d="M105 88 L130 112 L96 116 L84 106 Z M272 76 L296 104 L264 108 L250 98 Z" fill="#F2EFE8"/><rect y="180" width="380" height="64" fill="#283C4D" opacity="0.85"/>`,
    night: `<rect width="380" height="244" fill="#1E1D24"/><rect x="42" y="64" width="66" height="180" fill="#2E2C38"/><rect x="128" y="42" width="84" height="202" fill="#383546"/><rect x="234" y="78" width="92" height="166" fill="#2B2934"/><circle cx="88" cy="112" r="14" fill="#E0A854" opacity="0.85"/><circle cx="172" cy="96" r="18" fill="#C85340" opacity="0.85"/><circle cx="276" cy="134" r="15" fill="#5A8AB5" opacity="0.85"/>`,
    coffee: `<rect width="380" height="244" fill="#DEC8AA"/><circle cx="190" cy="122" r="64" fill="#FAF5EB"/><circle cx="190" cy="122" r="50" fill="#8E5B3A"/><path d="M190 96 C206 106 206 130 190 144 C174 130 174 106 190 96 Z" fill="#F4E8D4" opacity="0.85"/>`,
    park: `<rect width="380" height="244" fill="#BFD1AC"/><ellipse cx="190" cy="200" rx="220" ry="74" fill="#6F8F5B"/><circle cx="190" cy="128" r="38" fill="#C98F54"/><circle cx="162" cy="116" r="16" fill="#A6703B"/><circle cx="218" cy="116" r="16" fill="#A6703B"/><circle cx="178" cy="124" r="4.5" fill="#1E1D19"/><circle cx="202" cy="124" r="4.5" fill="#1E1D19"/>`,
    dup: `<rect width="380" height="244" fill="#D5A697"/><rect x="112" y="34" width="156" height="176" rx="12" fill="#FCF9F2" stroke="#A95140" stroke-width="2.5"/><rect x="132" y="64" width="116" height="12" rx="6" fill="#A95140" opacity="0.75"/><rect x="132" y="92" width="90" height="10" rx="5" fill="#CFC4B2"/><rect x="132" y="148" width="116" height="32" rx="8" fill="#F5E5DF"/>`
  };
  const body = scenes[scene] || scenes.sunset;
  const safeTitle = title.replace(/[<>&"]/g, "");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="380" height="244" viewBox="0 0 380 244">${body}<rect x="12" y="206" width="${Math.max(88, safeTitle.length * 14 + 24)}" height="24" rx="12" fill="rgba(24,22,18,0.58)"/><text x="24" y="222" fill="#FAF6EE" font-size="11.5" font-family="sans-serif" font-weight="600">${safeTitle}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
