import { performance } from "node:perf_hooks";
import { stepSimulationBarnesHut, stepSimulationNaive } from "../src/utils/forceGraphPhysics.ts";

function makeNodes(n) {
  const nodes = [];
  for (let i = 0; i < n; i++) {
    const a = i * 2.399963229728653;
    const r = 40 + Math.sqrt(i + 0.5) * 26;
    nodes.push({ x: Math.cos(a) * r, y: Math.sin(a) * r, vx: 0, vy: 0, radius: 18, mass: 1, pinned: false, isConcept: i < 12, isFocus: false });
  }
  return nodes;
}

for (const n of [400, 1000, 2000]) {
  const a = makeNodes(n);
  const t0 = performance.now();
  for (let i = 0; i < 60; i++) stepSimulationNaive(a, [], 0.95 - (i / 60) * 0.7, 2600, false);
  const naiveMs = performance.now() - t0;

  const b = makeNodes(n);
  const t1 = performance.now();
  for (let i = 0; i < 60; i++) stepSimulationBarnesHut(b, [], 0.95 - (i / 60) * 0.7, 2600, false);
  const bhMs = performance.now() - t1;

  console.log(`BENCH force_${n}_x60: naive=${naiveMs.toFixed(2)} ms  barnes_hut=${bhMs.toFixed(2)} ms  speedup=${(naiveMs / bhMs).toFixed(2)}x`);
}

const deck = Array.from({ length: 5000 }, (_, i) => ({ id: i }));
const markedArr = Array.from({ length: 2500 }, (_, i) => i * 2);
const tArr = performance.now();
const filteredArr = deck.filter((p) => markedArr.includes(p.id));
const arrMs = performance.now() - tArr;
const markedSet = new Set(markedArr);
const tSet = performance.now();
const filteredSet = deck.filter((p) => markedSet.has(p.id));
const setMs = performance.now() - tSet;
console.log(`BENCH swipe_filter_5k_x_2.5k: array=${arrMs.toFixed(2)} ms  set=${setMs.toFixed(2)} ms  speedup=${(arrMs / Math.max(setMs, 0.01)).toFixed(1)}x (count=${filteredArr.length}/${filteredSet.length})`);
