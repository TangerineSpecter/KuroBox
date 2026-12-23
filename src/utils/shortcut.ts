export function isWindowsPlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  return /Win/i.test(navigator.platform || navigator.userAgent);
}

export const DEFAULT_SEARCH_SHORTCUT = isWindowsPlatform() ? "Ctrl+K" : "Meta+K";
export const SEARCH_SHORTCUT_PRESETS = isWindowsPlatform()
  ? (["Ctrl+K", "Ctrl+F", "Ctrl+Shift+K", "Alt+K", "Ctrl+/"] as const)
  : (["Meta+K", "Meta+F", "Meta+Shift+K", "Alt+K", "Meta+/"] as const);

const CODE_TO_KEY: Record<string, string> = {
  Space: "Space",
  Slash: "/",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  BracketLeft: "[",
  BracketRight: "]",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: "."
};

const RESERVED_SYSTEM_SHORTCUTS = isWindowsPlatform()
  ? new Set([
      "Ctrl+C",
      "Ctrl+V",
      "Ctrl+X",
      "Ctrl+A",
      "Ctrl+Z",
      "Ctrl+W",
      "Ctrl+Q",
      "Alt+F4",
      "Alt+Tab"
    ])
  : new Set([
      "Meta+Q",
      "Meta+W",
      "Meta+H",
      "Meta+M",
      "Meta+C",
      "Meta+V",
      "Meta+X",
      "Meta+A",
      "Meta+Z",
      "Meta+Tab"
    ]);

function isFunctionKey(key: string): boolean {
  const match = /^F([1-9]|1[0-2])$/.exec(key);
  return Boolean(match);
}

function normalizePrimaryKey(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.toLowerCase() === "space") return "Space";
  if (trimmed.length === 1) {
    if (/^[a-zA-Z]$/.test(trimmed)) return trimmed.toUpperCase();
    if (/^[0-9/\-=`[\];',.]$/.test(trimmed)) return trimmed;
    return null;
  }
  const upper = trimmed.toUpperCase();
  return isFunctionKey(upper) ? upper : null;
}

function extractKeyFromEvent(e: KeyboardEvent): string | null {
  if (e.code) {
    if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
    if (/^Digit[0-9]$/.test(e.code)) return e.code.slice(5);
    if (/^F([1-9]|1[0-2])$/.test(e.code)) return e.code;
    if (e.code in CODE_TO_KEY) return CODE_TO_KEY[e.code]!;
  }
  return normalizePrimaryKey(e.key);
}

interface ParsedShortcut {
  meta: boolean;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

function parseShortcut(raw?: string | null): ParsedShortcut | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return null;
  let meta = false;
  let ctrl = false;
  let alt = false;
  let shift = false;
  let key: string | null = null;

  for (const token of trimmed.split("+")) {
    const part = token.trim();
    if (!part) return null;
    switch (part.toLowerCase()) {
      case "meta":
      case "cmd":
      case "command":
      case "super":
        meta = true;
        break;
      case "ctrl":
      case "control":
        ctrl = true;
        break;
      case "alt":
      case "option":
      case "opt":
        alt = true;
        break;
      case "shift":
        shift = true;
        break;
      default: {
        if (key !== null) return null;
        const normalized = normalizePrimaryKey(part);
        if (!normalized) return null;
        key = normalized;
      }
    }
  }

  if (!key) return null;
  if (!isFunctionKey(key) && !meta && !ctrl && !alt) return null;
  return { meta, ctrl, alt, shift, key };
}

function serializeShortcut(parsed: ParsedShortcut): string {
  const parts: string[] = [];
  if (parsed.meta) parts.push("Meta");
  if (parsed.ctrl) parts.push("Ctrl");
  if (parsed.alt) parts.push("Alt");
  if (parsed.shift) parts.push("Shift");
  parts.push(parsed.key);
  return parts.join("+");
}

/** 与 Rust 侧保持一致：空串表示禁用，非法组合回退默认 `Meta+K`。 */
export function normalizeSearchShortcut(raw?: string | null): string {
  if (raw === undefined || raw === null) return DEFAULT_SEARCH_SHORTCUT;
  const trimmed = raw.trim();
  if (!trimmed) return "";
  const parsed = parseShortcut(trimmed);
  return parsed ? serializeShortcut(parsed) : DEFAULT_SEARCH_SHORTCUT;
}

/** 渲染为当前平台视觉惯例文案（macOS 如 `⇧⌘K`，Windows 如 `Ctrl+Shift+K`），禁用时返回空串。 */
export function formatShortcutForDisplay(shortcut: string): string {
  const trimmed = (shortcut ?? "").trim();
  if (!trimmed) return "";
  const parsed = parseShortcut(trimmed);
  if (!parsed) return "";
  if (isWindowsPlatform()) {
    const parts: string[] = [];
    if (parsed.ctrl) parts.push("Ctrl");
    if (parsed.alt) parts.push("Alt");
    if (parsed.shift) parts.push("Shift");
    if (parsed.meta) parts.push("Win");
    parts.push(parsed.key);
    return parts.join("+");
  }
  let prefix = "";
  if (parsed.ctrl) prefix += "⌃";
  if (parsed.alt) prefix += "⌥";
  if (parsed.shift) prefix += "⇧";
  if (parsed.meta) prefix += "⌘";
  return `${prefix}${parsed.key}`;
}

export function matchesShortcut(e: KeyboardEvent, shortcut: string): boolean {
  if (!shortcut || e.isComposing) return false;
  const parsed = parseShortcut(shortcut);
  if (!parsed) return false;
  if (
    e.metaKey !== parsed.meta ||
    e.ctrlKey !== parsed.ctrl ||
    e.altKey !== parsed.alt ||
    e.shiftKey !== parsed.shift
  ) {
    return false;
  }
  const eventKey = extractKeyFromEvent(e);
  return eventKey === parsed.key;
}

export function captureShortcutFromEvent(e: KeyboardEvent): {
  shortcut: string | null;
  ignored?: boolean;
  error?: string;
} {
  if (
    e.key === "Meta" ||
    e.key === "Control" ||
    e.key === "Alt" ||
    e.key === "Shift"
  ) {
    return { shortcut: null, ignored: true };
  }

  const key = extractKeyFromEvent(e);
  if (!key) {
    return {
      shortcut: null,
      error: "暂不支持该按键，请尝试字母、数字、/、Space 或 F1-F12"
    };
  }

  if (!isFunctionKey(key) && !e.metaKey && !e.ctrlKey && !e.altKey) {
    return {
      shortcut: null,
      error: isWindowsPlatform()
        ? "请配合 Ctrl / Alt 修饰键使用，避免与打字或划一划冲突"
        : "请配合 ⌘ / ⌃ / ⌥ 修饰键使用，避免与打字或划一划冲突"
    };
  }

  const shortcut = serializeShortcut({
    meta: e.metaKey,
    ctrl: e.ctrlKey,
    alt: e.altKey,
    shift: e.shiftKey,
    key
  });

  if (RESERVED_SYSTEM_SHORTCUTS.has(shortcut)) {
    return {
      shortcut: null,
      error: "该组合为系统常用快捷键，请换一个组合"
    };
  }

  return { shortcut };
}
