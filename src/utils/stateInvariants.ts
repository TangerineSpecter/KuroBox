/**
 * 前端关键不变量的纯函数内核（无 DOM / Vue 依赖），供组件、Store 与属性测试共同复用。
 */

/** Bug d2298e3：系统删除取消或部分失败时，仅移除真实成功删除项，100% 保留失败/取消项。 */
export function resolveCleanupRetention(
  targets: number[],
  failedIds: number[],
  cancelled: boolean
): { removedIds: Set<number>; retainedIds: number[] } {
  if (cancelled) {
    return { removedIds: new Set(), retainedIds: [...targets] };
  }
  const failedSet = new Set(failedIds);
  const removedIds = new Set<number>();
  const retainedIds: number[] = [];
  for (const id of targets) {
    if (failedSet.has(id)) {
      retainedIds.push(id);
    } else {
      removedIds.add(id);
    }
  }
  return { removedIds, retainedIds };
}

/** Bug 40f7d27：仅当内存状态仍是本次乐观写入产生的值时才回滚，避免覆盖并发新修改。 */
export function shouldRollbackSetting<T>(current: T, written: T): boolean {
  return current === written;
}

/** Bug 675d493：按指定年份计算峰值月份（永不误用全局历史峰值月）。 */
export function computePeakMonthForYear(
  months: ReadonlyArray<{ month: number; count: number }>
): { month: number; count: number } | null {
  let best: { month: number; count: number } | null = null;
  for (const item of months) {
    if (item.count <= 0) continue;
    if (!best || item.count > best.count || (item.count === best.count && item.month < best.month)) {
      best = { month: item.month, count: item.count };
    }
  }
  return best;
}

/** SimilarGroupCard 不变量：成员变动重算待删集合时，推荐保留项绝不默认进入待删集合。 */
export function computeDefaultGroupSelection(
  members: ReadonlyArray<{ assetId: number; isRecommended: boolean }>
): Set<number> {
  const next = new Set<number>();
  for (const m of members) {
    if (!m.isRecommended) next.add(m.assetId);
  }
  return next;
}

/** 按 (assetId, field) 维护独立乐观更新序号，修复跨字段并发失败时跳过回滚的 Bug。 */
export class FieldMutationTracker {
  private seq = new Map<string, number>();

  begin(assetId: number, field: string): number {
    const key = `${assetId}:${field}`;
    const next = (this.seq.get(key) ?? 0) + 1;
    this.seq.set(key, next);
    return next;
  }

  isLatest(assetId: number, field: string, token: number): boolean {
    return this.seq.get(`${assetId}:${field}`) === token;
  }
}

/** 快捷键隔离与 Esc 分层关闭纯状态机（对齐 AGENTS.md 桌面交互红线）。 */
export interface ShortcutGuardState {
  defaultPrevented: boolean;
  isComposing: boolean;
  lightboxOpen: boolean;
  studioWorking: boolean;
  cleanupModalOpen: boolean;
  settingsOpen: boolean;
  scanSourceOpen: boolean;
  domModalOpen: boolean;
  swipeFilterOpen: boolean;
  inputFocused: boolean;
}

export function decideSwipeKeyAction(
  key: string,
  s: ShortcutGuardState
): "ignore" | "close_filter" | "swipe_action" {
  if (s.defaultPrevented || s.isComposing) return "ignore";
  if (s.lightboxOpen || s.cleanupModalOpen || s.settingsOpen || s.scanSourceOpen || s.domModalOpen) {
    return "ignore";
  }
  if (s.swipeFilterOpen) return key === "Escape" ? "close_filter" : "ignore";
  if (s.inputFocused) return "ignore";
  return "swipe_action";
}

export function shouldInterceptLightboxEscape(
  studioWorking: boolean,
  reviewHasPending: boolean
): boolean {
  return studioWorking || reviewHasPending;
}

export function shouldAllowGlobalSearchShortcut(s: ShortcutGuardState): boolean {
  if (s.defaultPrevented || s.isComposing) return false;
  return !(s.lightboxOpen || s.cleanupModalOpen || s.settingsOpen || s.scanSourceOpen || s.domModalOpen);
}
