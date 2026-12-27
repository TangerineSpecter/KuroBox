export interface PhysicsNode {
  x: number;
  y: number;
  vx: number;
  vy: number;
  radius: number;
  mass: number;
  pinned: boolean;
  isConcept: boolean;
  isFocus: boolean;
}

export interface PhysicsEdge {
  source: PhysicsNode;
  target: PhysicsNode;
  ideal: number;
  stiffness: number;
}

export interface QuadNode {
  cx: number;
  cy: number;
  half: number;
  mass: number;
  mx: number;
  my: number;
  body: PhysicsNode | null;
  nw: QuadNode | null;
  ne: QuadNode | null;
  sw: QuadNode | null;
  se: QuadNode | null;
}

const THETA = 0.72;
const MAX_DEPTH = 14;

function insertQuad(node: QuadNode, body: PhysicsNode, depth: number): void {
  const w = Math.sqrt(body.mass);
  if (node.mass === 0) {
    node.body = body;
    node.mass = w;
    node.mx = body.x * w;
    node.my = body.y * w;
    return;
  }

  if (node.body !== null) {
    if (depth >= MAX_DEPTH || (Math.abs(node.body.x - body.x) < 1e-3 && Math.abs(node.body.y - body.y) < 1e-3)) {
      node.mass += w;
      node.mx += body.x * w;
      node.my += body.y * w;
      return;
    }
    const existing = node.body;
    node.body = null;
    insertChild(node, existing, depth + 1);
  }

  node.mass += w;
  node.mx += body.x * w;
  node.my += body.y * w;
  insertChild(node, body, depth + 1);
}

function insertChild(node: QuadNode, body: PhysicsNode, depth: number): void {
  const h = node.half * 0.5;
  const east = body.x >= node.cx;
  const south = body.y >= node.cy;
  const key = south ? (east ? "se" : "sw") : (east ? "ne" : "nw");
  let child = node[key];
  if (!child) {
    child = {
      cx: node.cx + (east ? h : -h),
      cy: node.cy + (south ? h : -h),
      half: h,
      mass: 0,
      mx: 0,
      my: 0,
      body: null,
      nw: null,
      ne: null,
      sw: null,
      se: null,
    };
    node[key] = child;
  }
  insertQuad(child, body, depth);
}

function applyBarnesHut(
  tree: QuadNode | null,
  body: PhysicsNode,
  repStrength: number,
  alpha: number,
  thetaSq: number
): void {
  if (!tree || tree.mass === 0 || tree.body === body) return;
  const cmx = tree.mx / tree.mass;
  const cmy = tree.my / tree.mass;
  const dx = cmx - body.x;
  const dy = cmy - body.y;
  const distSq = dx * dx + dy * dy;
  const width = tree.half * 2;

  if (tree.body !== null || (width * width) < thetaSq * distSq) {
    if (distSq < 1e-4) return;
    const invDist = 1 / Math.sqrt(distSq);
    const bodyW = Math.sqrt(body.mass);
    const rep = ((repStrength * alpha) / Math.max(distSq, 360)) * bodyW * tree.mass;
    const fx = dx * invDist * rep;
    const fy = dy * invDist * rep;
    body.vx -= fx / body.mass;
    body.vy -= fy / body.mass;
    return;
  }

  applyBarnesHut(tree.nw, body, repStrength, alpha, thetaSq);
  applyBarnesHut(tree.ne, body, repStrength, alpha, thetaSq);
  applyBarnesHut(tree.sw, body, repStrength, alpha, thetaSq);
  applyBarnesHut(tree.se, body, repStrength, alpha, thetaSq);
}

/** O(N log N) Barnes-Hut 四叉树斥力 + 空间哈希网格碰撞分离 + 弹簧/向心步进。 */
export function stepSimulationBarnesHut(
  nodes: PhysicsNode[],
  edges: PhysicsEdge[],
  alpha: number,
  repulsionStrength: number,
  hasFocusMode: boolean
): void {
  const count = nodes.length;
  if (count === 0) return;

  // 1. 构建包围盒与四叉树（O(N log N)）
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  let maxRadius = 20;
  for (let i = 0; i < count; i++) {
    const n = nodes[i];
    if (n.x < minX) minX = n.x;
    if (n.x > maxX) maxX = n.x;
    if (n.y < minY) minY = n.y;
    if (n.y > maxY) maxY = n.y;
    if (n.radius > maxRadius) maxRadius = n.radius;
  }
  const span = Math.max(maxX - minX, maxY - minY, 64) * 0.55;
  const root: QuadNode = {
    cx: (minX + maxX) * 0.5,
    cy: (minY + maxY) * 0.5,
    half: span,
    mass: 0,
    mx: 0,
    my: 0,
    body: null,
    nw: null,
    ne: null,
    sw: null,
    se: null,
  };
  for (let i = 0; i < count; i++) insertQuad(root, nodes[i], 0);

  const thetaSq = THETA * THETA;
  for (let i = 0; i < count; i++) {
    const n = nodes[i];
    if (!n.pinned) applyBarnesHut(root, n, repulsionStrength, alpha, thetaSq);
  }

  // 2. 空间哈希网格碰撞分离（均摊 O(N)）
  const cellSize = Math.max(64, maxRadius * 2 + 48);
  const invCell = 1 / cellSize;
  const grid = new Map<number, number[]>();
  const hashCell = (gx: number, gy: number) => ((gx + 32768) << 16) ^ (gy + 32768);
  for (let i = 0; i < count; i++) {
    const gx = Math.floor(nodes[i].x * invCell);
    const gy = Math.floor(nodes[i].y * invCell);
    const key = hashCell(gx, gy);
    let bucket = grid.get(key);
    if (!bucket) {
      bucket = [];
      grid.set(key, bucket);
    }
    bucket.push(i);
  }

  for (let i = 0; i < count; i++) {
    const a = nodes[i];
    const gx = Math.floor(a.x * invCell);
    const gy = Math.floor(a.y * invCell);
    for (let oy = -1; oy <= 1; oy++) {
      for (let ox = -1; ox <= 1; ox++) {
        const bucket = grid.get(hashCell(gx + ox, gy + oy));
        if (!bucket) continue;
        for (let bi = 0; bi < bucket.length; bi++) {
          const j = bucket[bi];
          if (j <= i) continue;
          const b = nodes[j];
          let dx = b.x - a.x;
          let dy = b.y - a.y;
          let distSq = dx * dx + dy * dy;
          if (distSq < 1) {
            dx = ((i + 1) % 3) - 1 || 0.7;
            dy = ((j + 2) % 3) - 1 || -0.7;
            distSq = dx * dx + dy * dy;
          }
          const minGap = a.radius + b.radius + (a.isConcept || b.isConcept ? 30 : a.isFocus || b.isFocus ? 46 : 24);
          if (distSq >= minGap * minGap) continue;
          const dist = Math.sqrt(distSq);
          const ux = dx / dist;
          const uy = dy / dist;
          const push = (minGap - dist) * 0.42;
          if (!a.pinned && !b.pinned) {
            a.x -= ux * push * 0.5;
            a.y -= uy * push * 0.5;
            b.x += ux * push * 0.5;
            b.y += uy * push * 0.5;
          } else if (!a.pinned) {
            a.x -= ux * push;
            a.y -= uy * push;
          } else if (!b.pinned) {
            b.x += ux * push;
            b.y += uy * push;
          }
        }
      }
    }
  }

  applySpringsAndIntegrate(nodes, edges, alpha, hasFocusMode);
}

/** 朴素 O(N^2) 参考实现，用于差分属性测试与性能对比。 */
export function stepSimulationNaive(
  nodes: PhysicsNode[],
  edges: PhysicsEdge[],
  alpha: number,
  repulsionStrength: number,
  hasFocusMode: boolean
): void {
  const count = nodes.length;
  for (let i = 0; i < count; i++) {
    const a = nodes[i];
    for (let j = i + 1; j < count; j++) {
      const b = nodes[j];
      let dx = b.x - a.x;
      let dy = b.y - a.y;
      let distSq = dx * dx + dy * dy;
      if (distSq < 1) {
        dx = ((i + 1) % 3) - 1 || 0.7;
        dy = ((j + 2) % 3) - 1 || -0.7;
        distSq = dx * dx + dy * dy;
      }
      const dist = Math.sqrt(distSq);
      const ux = dx / dist;
      const uy = dy / dist;
      const rep = ((repulsionStrength * alpha) / Math.max(distSq, 360)) * Math.sqrt(a.mass * b.mass);
      const fx = ux * rep;
      const fy = uy * rep;
      if (!a.pinned) { a.vx -= fx / a.mass; a.vy -= fy / a.mass; }
      if (!b.pinned) { b.vx += fx / b.mass; b.vy += fy / b.mass; }
    }
  }
  applySpringsAndIntegrate(nodes, edges, alpha, hasFocusMode);
}

function applySpringsAndIntegrate(
  nodes: PhysicsNode[],
  edges: PhysicsEdge[],
  alpha: number,
  hasFocusMode: boolean
): void {
  for (let i = 0; i < edges.length; i++) {
    const edge = edges[i];
    const a = edge.source;
    const b = edge.target;
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const dist = Math.max(1, Math.sqrt(dx * dx + dy * dy));
    const stretch = (dist - edge.ideal) * edge.stiffness * alpha;
    const fx = (dx / dist) * stretch;
    const fy = (dy / dist) * stretch;
    if (!a.pinned) { a.vx += fx / a.mass; a.vy += fy / a.mass; }
    if (!b.pinned) { b.vx -= fx / b.mass; b.vy -= fy / b.mass; }
  }

  for (let i = 0; i < nodes.length; i++) {
    const n = nodes[i];
    if (n.pinned) continue;
    if (n.isFocus && hasFocusMode) {
      n.vx += -n.x * 0.18;
      n.vy += -n.y * 0.18;
    } else {
      const pull = n.isConcept ? 0.012 : 0.016;
      n.vx += -n.x * pull * alpha;
      n.vy += -n.y * pull * alpha;
    }
    n.vx *= 0.8;
    n.vy *= 0.8;
    if (!Number.isFinite(n.vx)) n.vx = 0;
    if (!Number.isFinite(n.vy)) n.vy = 0;
    n.x += Math.max(-24, Math.min(24, n.vx));
    n.y += Math.max(-24, Math.min(24, n.vy));
  }
}
