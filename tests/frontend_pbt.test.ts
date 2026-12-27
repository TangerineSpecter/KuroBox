import test from "node:test";
import assert from "node:assert/strict";
import { checkProp } from "./pbt_harness.ts";
import {
  computeDefaultGroupSelection,
  computePeakMonthForYear,
  decideSwipeKeyAction,
  FieldMutationTracker,
  resolveCleanupRetention,
  shouldAllowGlobalSearchShortcut,
  shouldInterceptLightboxEscape,
  shouldRollbackSetting
} from "../src/utils/stateInvariants.ts";
import {
  stepSimulationBarnesHut,
  stepSimulationNaive,
  type PhysicsNode
} from "../src/utils/forceGraphPhysics.ts";

test("PBT Bug d2298e3: cleanup retention preserves 100% of failed/cancelled items", () => {
  checkProp("d2298e3_retention", 300, (rng) => {
    const count = rng.int(0, 40);
    const targets = Array.from({ length: count }, (_, i) => i + 1);
    const failedIds = targets.filter(() => rng.bool() && rng.bool());
    const cancelled = rng.bool();
    const { removedIds, retainedIds } = resolveCleanupRetention(targets, failedIds, cancelled);

    assert.equal(removedIds.size + retainedIds.length, targets.length);
    if (cancelled) {
      assert.equal(removedIds.size, 0);
      assert.deepEqual(retainedIds, targets);
    } else {
      const retainedSet = new Set(retainedIds);
      for (const fid of failedIds) {
        assert.ok(retainedSet.has(fid), `failed id ${fid} must be retained`);
        assert.ok(!removedIds.has(fid), `failed id ${fid} must not be removed`);
      }
    }
  });
});

test("PBT Bug 40f7d27: concurrent setting rollback only reverts un-superseded value", () => {
  checkProp("40f7d27_settings_rollback", 200, (rng) => {
    const values = ["strict", "standard", "loose"] as const;
    const written = rng.pick(values);
    const current = rng.pick(values);
    assert.equal(shouldRollbackSetting(current, written), current === written);
  });
});

test("PBT Bug 675d493: peak month strictly belongs to active year argmax", () => {
  checkProp("675d493_peak_month", 250, (rng) => {
    const months = Array.from({ length: 12 }, (_, i) => ({
      month: i + 1,
      count: rng.int(0, 50)
    }));
    const peak = computePeakMonthForYear(months);
    const maxCount = Math.max(...months.map((m) => m.count));
    if (maxCount === 0) {
      assert.equal(peak, null);
    } else {
      assert.ok(peak !== null);
      assert.equal(peak.count, maxCount);
      assert.equal(months[peak.month - 1].count, maxCount);
    }
  });
});

test("PBT SimilarGroupCard: recommended member is never default-selected for deletion", () => {
  checkProp("group_default_sel", 250, (rng) => {
    const n = rng.int(1, 15);
    const members = Array.from({ length: n }, (_, i) => ({
      assetId: i + 1,
      isRecommended: rng.bool()
    }));
    const sel = computeDefaultGroupSelection(members);
    for (const m of members) {
      assert.equal(sel.has(m.assetId), !m.isRecommended);
    }
  });
});

test("PBT CullingView: FieldMutationTracker isolates cross-field rollbacks", () => {
  checkProp("culling_field_tracker", 250, (rng) => {
    const tracker = new FieldMutationTracker();
    const tRating = tracker.begin(1, "rating");
    const tTheme = tracker.begin(1, "theme");
    // Modifying theme must NOT invalidate rating rollback token
    assert.equal(tracker.isLatest(1, "rating", tRating), true);
    assert.equal(tracker.isLatest(1, "theme", tTheme), true);
    const tRating2 = tracker.begin(1, "rating");
    assert.equal(tracker.isLatest(1, "rating", tRating), false);
    assert.equal(tracker.isLatest(1, "rating", tRating2), true);
    assert.equal(tracker.isLatest(1, "theme", tTheme), true);
    void rng;
  });
});

test("筛选展开时仅 Esc 关闭面板，方向键、空格和锁定键均不操作照片", () => {
  const state = {
    defaultPrevented: false, isComposing: false, lightboxOpen: false, studioWorking: false,
    cleanupModalOpen: false, settingsOpen: false, scanSourceOpen: false, domModalOpen: false,
    swipeFilterOpen: true, inputFocused: false
  };
  for (const key of ["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", " ", "l", "L"]) {
    assert.equal(decideSwipeKeyAction(key, state), "ignore");
  }
  assert.equal(decideSwipeKeyAction("Escape", state), "close_filter");
  assert.equal(decideSwipeKeyAction("ArrowDown", { ...state, swipeFilterOpen: false }), "swipe_action");
});

test("PBT Shortcuts: modal isolation and Esc layering invariants", () => {
  checkProp("shortcut_isolation", 300, (rng) => {
    const state = {
      defaultPrevented: rng.bool(),
      isComposing: rng.bool(),
      lightboxOpen: rng.bool(),
      studioWorking: rng.bool(),
      cleanupModalOpen: rng.bool(),
      settingsOpen: rng.bool(),
      scanSourceOpen: rng.bool(),
      domModalOpen: rng.bool(),
      swipeFilterOpen: rng.bool(),
      inputFocused: rng.bool()
    };
    const anyModal = state.lightboxOpen || state.cleanupModalOpen || state.settingsOpen || state.scanSourceOpen || state.domModalOpen;
    const key = rng.pick(["Escape", "ArrowLeft", "ArrowDown", " "]);
    const decision = decideSwipeKeyAction(key, state);
    if (anyModal || state.defaultPrevented || state.isComposing) {
      assert.equal(decision, "ignore", "swipe keys must be ignored whenever a modal is open");
      assert.equal(shouldAllowGlobalSearchShortcut(state), false);
    } else if (key === "Escape" && state.swipeFilterOpen) {
      assert.equal(decision, "close_filter");
    }
    if (state.studioWorking) {
      assert.equal(shouldInterceptLightboxEscape(true, false), true);
    }
  });
});

test("PBT ForceGraphPhysics: Barnes-Hut matches naive finite/bounded invariants", () => {
  checkProp("barnes_hut_invariants", 40, (rng) => {
    const n = rng.int(10, 45);
    const base: PhysicsNode[] = Array.from({ length: n }, (_, i) => ({
      x: rng.float(-300, 300),
      y: rng.float(-300, 300),
      vx: 0,
      vy: 0,
      radius: 18,
      mass: i < 4 ? 2.4 : 1.0,
      pinned: false,
      isConcept: i < 4,
      isFocus: false
    }));
    const bh = base.map((p) => ({ ...p }));
    const naive = base.map((p) => ({ ...p }));
    stepSimulationBarnesHut(bh, [], 0.6, 2000, false);
    stepSimulationNaive(naive, [], 0.6, 2000, false);

    let sameDirCount = 0;
    for (let i = 0; i < n; i++) {
      assert.ok(Number.isFinite(bh[i].x) && Number.isFinite(bh[i].y));
      // 速度步长限幅 24px + 刚体碰撞分离上界
      assert.ok(Math.abs(bh[i].x - base[i].x) <= 80);
      assert.ok(Math.abs(bh[i].y - base[i].y) <= 80);
      const dot = bh[i].vx * naive[i].vx + bh[i].vy * naive[i].vy;
      if (dot >= 0) sameDirCount++;
    }
    // Majority of repulsion vectors should agree in direction with exact O(N^2)
    assert.ok(sameDirCount / n >= 0.85, `direction agreement too low: ${sameDirCount}/${n}`);
  });
});

test("PBT swipeMarkedIds: Set lookup matches Array.includes identically", () => {
  checkProp("set_vs_array_filter", 200, (rng) => {
    const deck = Array.from({ length: rng.int(0, 80) }, (_, i) => ({ id: i }));
    const markedArr = Array.from({ length: rng.int(0, 50) }, () => rng.int(0, 90));
    const markedSet = new Set(markedArr);
    assert.deepEqual(
      deck.filter((p) => markedSet.has(p.id)),
      deck.filter((p) => markedArr.includes(p.id))
    );
  });
});
