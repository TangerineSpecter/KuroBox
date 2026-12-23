import type { GraphEdgeDto, GraphNodeDto, SemanticGraphMode } from "@/types/media";

export type ConceptFamilyId = "pet" | "people" | "nature" | "culture" | "utility";

export interface ConceptFamilyMeta {
  id: ConceptFamilyId;
  label: string;
  color: string;
  glow: string;
}

export const CONCEPT_FAMILIES: ConceptFamilyMeta[] = [
  { id: "pet", label: "宠物 · 动物", color: "#D6B86C", glow: "rgba(214, 184, 108, 0.34)" },
  { id: "people", label: "人物 · 生活", color: "#C86D58", glow: "rgba(200, 109, 88, 0.34)" },
  { id: "nature", label: "自然 · 城市", color: "#6D93B5", glow: "rgba(109, 147, 181, 0.34)" },
  { id: "culture", label: "次元 · 娱乐", color: "#A882A6", glow: "rgba(168, 130, 166, 0.34)" },
  { id: "utility", label: "界面 · 文档", color: "#7D9B7E", glow: "rgba(125, 155, 126, 0.34)" }
];

const FAMILY_MAP = new Map<ConceptFamilyId, ConceptFamilyMeta>(
  CONCEPT_FAMILIES.map((f) => [f.id, f])
);

const TAG_FAMILY_MAP: Record<string, ConceptFamilyId> = {
  cat: "pet",
  dog: "pet",
  bird: "pet",
  animal: "pet",
  people: "people",
  portrait: "people",
  selfie: "people",
  group: "people",
  wedding: "people",
  food: "people",
  drink: "people",
  sports: "people",
  scenery: "nature",
  sunset: "nature",
  sky: "nature",
  sea: "nature",
  snow: "nature",
  flower: "nature",
  mountain: "nature",
  building: "nature",
  street: "nature",
  night: "nature",
  car: "nature",
  camera: "nature",
  phone: "people",
  raw: "nature",
  anime: "culture",
  comic: "culture",
  illustration: "culture",
  figure: "culture",
  cosplay: "culture",
  game: "culture",
  gameScore: "culture",
  meme: "culture",
  sticker: "culture",
  avatar: "culture",
  screen: "utility",
  shopping: "utility",
  chat: "utility",
  payment: "utility",
  map: "utility",
  social: "utility",
  document: "utility",
  receipt: "utility",
  qr: "utility",
  code: "utility",
  slides: "utility",
  board: "utility",
  chart: "utility"
};

export function getConceptFamily(tagKey: string | null | undefined): ConceptFamilyMeta {
  const familyId: ConceptFamilyId = (tagKey && TAG_FAMILY_MAP[tagKey]) || "pet";
  return FAMILY_MAP.get(familyId) ?? CONCEPT_FAMILIES[0];
}

export interface SimNode {
  dto: GraphNodeDto;
  x: number;
  y: number;
  vx: number;
  vy: number;
  radius: number;
  mass: number;
  pinned: boolean;
  family: ConceptFamilyMeta;
}

export interface SimEdge {
  dto: GraphEdgeDto;
  source: SimNode;
  target: SimNode;
}

export interface GraphCallbacks {
  onHover?: (node: GraphNodeDto | null) => void;
  onSelect?: (node: GraphNodeDto | null) => void;
  onExplore?: (node: GraphNodeDto) => void;
  onZoomChange?: (scale: number) => void;
}

interface ThumbEntry {
  img: HTMLImageElement;
  status: "loading" | "loaded" | "error";
  lastUsed: number;
}

const MAX_THUMB_CACHE = 360;

export class ForceGraphEngine {
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private callbacks: GraphCallbacks;

  private mode: SemanticGraphMode = "overview";
  private focusId = "";
  private nodes: SimNode[] = [];
  private nodeMap = new Map<string, SimNode>();
  private edges: SimEdge[] = [];
  private adjacency = new Map<string, Set<string>>();

  private searchQuery = "";
  private matchedIds = new Set<string>();

  private hoveredId: string | null = null;
  private selectedId: string | null = null;
  private draggedNode: SimNode | null = null;
  private pointerAction: "none" | "pan" | "drag" = "none";
  private pointerDownPos = { x: 0, y: 0 };
  private pointerLastPos = { x: 0, y: 0 };
  private pointerMoved = false;

  // 相机状态（以画布中心为原点）
  private scale = 1;
  private tx = 0;
  private ty = 0;
  private targetCamera: { scale: number; tx: number; ty: number } | null = null;

  private width = 800;
  private height = 600;
  private dpr = 1;
  private alpha = 0;
  private rafId = 0;
  private dirty = false;
  private destroyed = false;
  private reducedMotion = false;

  private thumbCache = new Map<string, ThumbEntry>();
  private thumbTick = 0;

  constructor(canvas: HTMLCanvasElement, callbacks: GraphCallbacks = {}) {
    this.canvas = canvas;
    const context = canvas.getContext("2d");
    if (!context) {
      throw new Error("Canvas 2D context unavailable");
    }
    this.ctx = context;
    this.callbacks = callbacks;
    this.reducedMotion =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

    this.resize(canvas.clientWidth || 800, canvas.clientHeight || 600);
    this.bindEvents();
  }

  public resize(width: number, height: number) {
    if (width <= 0 || height <= 0) return;
    const hadEmpty = this.width <= 10 || this.height <= 10;
    const prevW = this.width;
    const prevH = this.height;
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.width = width;
    this.height = height;
    this.canvas.width = Math.round(width * this.dpr);
    this.canvas.height = Math.round(height * this.dpr);
    if (this.nodes.length > 0 && (hadEmpty || Math.abs(width - prevW) > 60 || Math.abs(height - prevH) > 60)) {
      this.fitToView(false);
    } else {
      this.requestDraw();
    }
  }

  public setData(
    mode: SemanticGraphMode,
    focusId: string,
    rawNodes: GraphNodeDto[],
    rawEdges: GraphEdgeDto[],
    preserveSelection = false
  ) {
    this.mode = mode;
    this.focusId = focusId;
    const prevSelected = preserveSelection ? this.selectedId : null;

    const maxConceptCount = Math.max(
      1,
      ...rawNodes.filter((n) => n.kind === "concept").map((n) => n.count)
    );

    const nextNodes: SimNode[] = [];
    const nextMap = new Map<string, SimNode>();

    // 确定性初始排布：概念节点按黄金角螺旋分布，照片节点围绕焦点或所属概念环绕排布
    const concepts = rawNodes.filter((n) => n.kind === "concept");
    const conceptTotal = Math.max(1, concepts.length);

    let conceptIdx = 0;
    for (const dto of rawNodes) {
      let radius = 18;
      if (dto.kind === "concept") {
        const ratio = Math.sqrt(Math.max(1, dto.count) / maxConceptCount);
        radius =
          mode === "overview"
            ? 24 + ratio * 22
            : dto.id === focusId
              ? 40
              : 24 + ratio * 10;
      } else {
        if (dto.id === focusId || dto.hop === 0) {
          radius = 36;
        } else if (dto.hop === 1) {
          radius = 23;
        } else {
          radius = 17;
        }
      }

      let x = 0;
      let y = 0;
      if (dto.id === focusId && mode !== "overview") {
        x = 0;
        y = 0;
      } else if (dto.kind === "concept") {
        const idx = conceptIdx++;
        const goldenAngle = idx * 2.399963229728653;
        const spread =
          mode === "overview"
            ? 145 + Math.sqrt((idx + 0.5) / conceptTotal) * 320
            : 310 + (idx % 2) * 55;
        x = Math.cos(goldenAngle) * spread;
        y = Math.sin(goldenAngle) * spread;
      } else {
        const seed = this.hashIndex(dto.id);
        const angle = (seed % 360) * (Math.PI / 180);
        const dist =
          mode === "overview"
            ? 210 + (seed % 180)
            : dto.hop <= 1
              ? 160 + (seed % 85)
              : 300 + (seed % 115);
        x = Math.cos(angle) * dist;
        y = Math.sin(angle) * dist;
      }

      const simNode: SimNode = {
        dto,
        x,
        y,
        vx: 0,
        vy: 0,
        radius,
        mass: dto.kind === "concept" ? 2.4 : dto.hop === 0 ? 3.0 : 1.0,
        pinned: false,
        family: getConceptFamily(dto.tagKey ?? dto.asset?.contentTags?.[0])
      };
      nextNodes.push(simNode);
      nextMap.set(dto.id, simNode);

      const url = dto.coverThumbUrl || dto.asset?.thumbUrl;
      if (url) {
        this.warmThumb(url);
      }
    }

    const nextEdges: SimEdge[] = [];
    const nextAdj = new Map<string, Set<string>>();
    for (const n of nextNodes) {
      nextAdj.set(n.dto.id, new Set());
    }

    for (const e of rawEdges) {
      const s = nextMap.get(e.source);
      const t = nextMap.get(e.target);
      if (!s || !t || s === t) continue;
      nextEdges.push({ dto: e, source: s, target: t });
      nextAdj.get(e.source)?.add(e.target);
      nextAdj.get(e.target)?.add(e.source);
    }

    // overview / topic 下把代表照片先放到所属概念附近，缩短初次收敛距离
    if (mode === "overview") {
      for (const edge of nextEdges) {
        if (edge.dto.kind === "concept_photo") {
          const concept = edge.source.dto.kind === "concept" ? edge.source : edge.target;
          const photo = concept === edge.source ? edge.target : edge.source;
          const seed = this.hashIndex(photo.dto.id);
          const angle = (seed % 360) * (Math.PI / 180);
          photo.x = concept.x + Math.cos(angle) * (concept.radius + 54);
          photo.y = concept.y + Math.sin(angle) * (concept.radius + 54);
        }
      }
    }

    this.nodes = nextNodes;
    this.nodeMap = nextMap;
    this.edges = nextEdges;
    this.adjacency = nextAdj;
    this.hoveredId = null;
    this.callbacks.onHover?.(null);
    this.selectedId = prevSelected && nextMap.has(prevSelected) ? prevSelected : null;
    this.updateSearchMatches();

    this.prewarm(this.reducedMotion ? 180 : 120);
    this.fitToView(false);
    this.alpha = this.reducedMotion ? 0 : 0.36;
    this.ensureLoop();
  }

  public setSearchQuery(query: string) {
    this.searchQuery = query.trim().toLowerCase();
    this.updateSearchMatches();
    this.requestDraw();
  }

  public setSelectedId(nodeId: string | null) {
    if (this.selectedId === nodeId) return;
    this.selectedId = nodeId && this.nodeMap.has(nodeId) ? nodeId : null;
    this.requestDraw();
  }

  public focusNode(nodeId: string, zoomMin = 1.05) {
    const node = this.nodeMap.get(nodeId);
    if (!node) return;
    this.selectedId = nodeId;
    const nextScale = Math.max(this.scale, zoomMin);
    this.targetCamera = {
      scale: nextScale,
      tx: -node.x * nextScale,
      ty: -node.y * nextScale
    };
    this.ensureLoop();
    this.callbacks.onSelect?.(node.dto);
  }

  public removeAssetNodes(assetIds: number[]) {
    if (!assetIds.length) return;
    const removeSet = new Set(assetIds.map((id) => `photo:${id}`));
    this.nodes = this.nodes.filter((n) => !removeSet.has(n.dto.id));
    for (const rid of removeSet) {
      this.nodeMap.delete(rid);
      this.adjacency.delete(rid);
    }
    this.edges = this.edges.filter(
      (e) => !removeSet.has(e.source.dto.id) && !removeSet.has(e.target.dto.id)
    );
    for (const peers of this.adjacency.values()) {
      for (const rid of removeSet) {
        peers.delete(rid);
      }
    }
    if (this.selectedId && removeSet.has(this.selectedId)) {
      this.selectedId = null;
      this.callbacks.onSelect?.(null);
    }
    if (this.hoveredId && removeSet.has(this.hoveredId)) {
      this.hoveredId = null;
      this.callbacks.onHover?.(null);
    }
    this.alpha = Math.max(this.alpha, 0.25);
    this.ensureLoop();
  }

  public zoomBy(factor: number) {
    const nextScale = Math.max(0.24, Math.min(3.4, this.scale * factor));
    const ratio = nextScale / this.scale;
    this.targetCamera = {
      scale: nextScale,
      tx: this.tx * ratio,
      ty: this.ty * ratio
    };
    this.ensureLoop();
  }

  public fitToView(animate = true) {
    if (this.nodes.length === 0) {
      this.scale = 1;
      this.tx = 0;
      this.ty = 0;
      this.targetCamera = null;
      this.callbacks.onZoomChange?.(1);
      this.requestDraw();
      return;
    }

    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const n of this.nodes) {
      const pad = n.radius + 28;
      minX = Math.min(minX, n.x - pad);
      maxX = Math.max(maxX, n.x + pad);
      minY = Math.min(minY, n.y - pad);
      maxY = Math.max(maxY, n.y + pad);
    }

    const spanX = Math.max(160, maxX - minX);
    const spanY = Math.max(160, maxY - minY);
    const padRatio = 0.84;
    const fitScale = Math.max(
      0.42,
      Math.min(1.35, Math.min((this.width * padRatio) / spanX, (this.height * padRatio) / spanY))
    );
    const cx = (minX + maxX) * 0.5;
    const cy = (minY + maxY) * 0.5;
    const nextTx = -cx * fitScale;
    const nextTy = -cy * fitScale;

    if (animate && !this.reducedMotion) {
      this.targetCamera = { scale: fitScale, tx: nextTx, ty: nextTy };
      this.ensureLoop();
    } else {
      this.targetCamera = null;
      this.scale = fitScale;
      this.tx = nextTx;
      this.ty = nextTy;
      this.callbacks.onZoomChange?.(this.scale);
      this.requestDraw();
    }
  }

  public reheat() {
    for (const n of this.nodes) {
      if (n.dto.id === this.focusId && this.mode !== "overview") continue;
      const seed = this.hashIndex(n.dto.id);
      n.vx += ((seed % 11) - 5) * 1.1;
      n.vy += (((seed >> 4) % 11) - 5) * 1.1;
    }
    this.alpha = 0.85;
    this.ensureLoop();
  }

  public destroy() {
    this.destroyed = true;
    if (this.rafId) {
      cancelAnimationFrame(this.rafId);
      this.rafId = 0;
    }
    this.unbindEvents();
  }

  private updateSearchMatches() {
    this.matchedIds.clear();
    if (!this.searchQuery) return;
    for (const n of this.nodes) {
      const hay = [
        n.dto.label,
        n.dto.tagKey ?? "",
        n.dto.asset?.filename ?? ""
      ]
        .join(" ")
        .toLowerCase();
      if (hay.includes(this.searchQuery)) {
        this.matchedIds.add(n.dto.id);
      }
    }
  }

  private hashIndex(key: string): number {
    let h = 2166136261;
    for (let i = 0; i < key.length; i += 1) {
      h ^= key.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return h >>> 0;
  }

  private prewarm(iterations: number) {
    this.alpha = 1.0;
    for (let i = 0; i < iterations; i += 1) {
      this.stepSimulation(0.95 - (i / iterations) * 0.72);
    }
    for (const n of this.nodes) {
      n.vx = 0;
      n.vy = 0;
    }
  }

  private stepSimulation(alpha: number) {
    const count = this.nodes.length;
    if (count === 0) return;

    const repulsionStrength = this.mode === "overview" ? 2600 : 1950;

    // 1. 节点间斥力 + 碰撞分离
    for (let i = 0; i < count; i += 1) {
      const a = this.nodes[i];
      for (let j = i + 1; j < count; j += 1) {
        const b = this.nodes[j];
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

        // 电荷排斥
        const rep = ((repulsionStrength * alpha) / Math.max(distSq, 360)) * Math.sqrt(a.mass * b.mass);
        const fx = ux * rep;
        const fy = uy * rep;
        if (!a.pinned) {
          a.vx -= fx / a.mass;
          a.vy -= fy / a.mass;
        }
        if (!b.pinned) {
          b.vx += fx / b.mass;
          b.vy += fy / b.mass;
        }

        // 碰撞刚体分离（保证图标与标签留白）
        const minGap =
          a.radius +
          b.radius +
          (a.dto.kind === "concept" || b.dto.kind === "concept"
            ? 30
            : a.dto.id === this.focusId || b.dto.id === this.focusId
              ? 46
              : 24);
        if (dist < minGap) {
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

    // 2. 连线弹簧引力
    for (const edge of this.edges) {
      const a = edge.source;
      const b = edge.target;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const dist = Math.max(1, Math.sqrt(dx * dx + dy * dy));

      let ideal = 130;
      let stiffness = 0.08;
      if (edge.dto.kind === "concept_concept") {
        ideal = 225 - edge.dto.weight * 55;
        stiffness = 0.055;
      } else if (edge.dto.kind === "concept_photo") {
        ideal = this.mode === "topic" ? 185 : 112;
        stiffness = this.mode === "topic" ? 0.065 : 0.11;
      } else {
        const involvesFocus =
          this.mode === "photo" &&
          (edge.source.dto.id === this.focusId || edge.target.dto.id === this.focusId);
        ideal = involvesFocus
          ? 188 - edge.dto.weight * 48
          : 158 - edge.dto.weight * 52;
        stiffness = 0.095;
      }

      const stretch = (dist - ideal) * stiffness * alpha;
      const fx = (dx / dist) * stretch;
      const fy = (dy / dist) * stretch;
      if (!a.pinned) {
        a.vx += fx / a.mass;
        a.vy += fy / a.mass;
      }
      if (!b.pinned) {
        b.vx -= fx / b.mass;
        b.vy -= fy / b.mass;
      }
    }

    // 3. 向心引力与焦点锚定
    for (const n of this.nodes) {
      if (n.pinned) continue;
      if (n.dto.id === this.focusId && this.mode !== "overview") {
        n.vx += -n.x * 0.18;
        n.vy += -n.y * 0.18;
      } else {
        const pull = n.dto.kind === "concept" ? 0.012 : 0.016;
        n.vx += -n.x * pull * alpha;
        n.vy += -n.y * pull * alpha;
      }
      n.vx *= 0.80;
      n.vy *= 0.80;
      n.x += Math.max(-24, Math.min(24, n.vx));
      n.y += Math.max(-24, Math.min(24, n.vy));
    }
  }

  private ensureLoop() {
    if (this.destroyed) return;
    if (!this.rafId) {
      this.rafId = requestAnimationFrame(this.tick);
    }
  }

  private requestDraw() {
    this.dirty = true;
    this.ensureLoop();
  }

  private tick = () => {
    this.rafId = 0;
    if (this.destroyed) return;

    let keepGoing = false;

    if (this.alpha > 0.008) {
      this.stepSimulation(this.alpha);
      this.alpha *= 0.945;
      keepGoing = true;
    } else if (this.draggedNode) {
      this.stepSimulation(0.08);
      keepGoing = true;
    } else {
      this.alpha = 0;
    }

    if (this.targetCamera) {
      const ds = this.targetCamera.scale - this.scale;
      const dx = this.targetCamera.tx - this.tx;
      const dy = this.targetCamera.ty - this.ty;
      if (Math.abs(ds) < 0.001 && Math.abs(dx) < 0.4 && Math.abs(dy) < 0.4) {
        this.scale = this.targetCamera.scale;
        this.tx = this.targetCamera.tx;
        this.ty = this.targetCamera.ty;
        this.targetCamera = null;
      } else {
        this.scale += ds * 0.22;
        this.tx += dx * 0.22;
        this.ty += dy * 0.22;
        keepGoing = true;
      }
      this.callbacks.onZoomChange?.(this.scale);
    }

    this.draw();
    this.dirty = false;

    if (keepGoing || this.dirty) {
      this.rafId = requestAnimationFrame(this.tick);
    }
  };

  private draw() {
    const ctx = this.ctx;
    const w = this.width;
    const h = this.height;

    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    // 1. 深炭画廊背景 + 微暖暗角
    ctx.fillStyle = "#181714";
    ctx.fillRect(0, 0, w, h);

    const vignette = ctx.createRadialGradient(
      w * 0.5,
      h * 0.48,
      Math.min(w, h) * 0.16,
      w * 0.5,
      h * 0.5,
      Math.max(w, h) * 0.78
    );
    vignette.addColorStop(0, "rgba(214, 184, 108, 0.045)");
    vignette.addColorStop(1, "rgba(12, 11, 9, 0.45)");
    ctx.fillStyle = vignette;
    ctx.fillRect(0, 0, w, h);

    // 2. 极轻视差鎏金点阵网格
    const step = Math.max(24, 38 * Math.min(1.4, Math.max(0.65, this.scale)));
    const ox = ((w * 0.5 + this.tx) % step + step) % step;
    const oy = ((h * 0.5 + this.ty) % step + step) % step;
    ctx.fillStyle = "rgba(214, 184, 108, 0.075)";
    for (let gx = ox; gx < w; gx += step) {
      for (let gy = oy; gy < h; gy += step) {
        ctx.fillRect(gx - 0.75, gy - 0.75, 1.5, 1.5);
      }
    }

    // 进入世界坐标系
    ctx.translate(w * 0.5 + this.tx, h * 0.5 + this.ty);
    ctx.scale(this.scale, this.scale);

    const activeFocus = this.hoveredId ?? this.selectedId;
    const activeNeighbors = activeFocus ? this.adjacency.get(activeFocus) : undefined;
    const hasSearch = this.searchQuery.length > 0;

    // 3. 连线绘制
    for (const edge of this.edges) {
      const sId = edge.source.dto.id;
      const tId = edge.target.dto.id;
      const isActiveEdge =
        activeFocus !== null && (sId === activeFocus || tId === activeFocus);

      let alpha = edge.dto.kind === "concept_concept" ? 0.36 : 0.24;
      if (activeFocus !== null) {
        alpha = isActiveEdge ? 0.92 : 0.06;
      } else if (hasSearch) {
        const hit = this.matchedIds.has(sId) || this.matchedIds.has(tId);
        alpha = hit ? 0.62 : 0.07;
      }

      ctx.save();
      ctx.globalAlpha = alpha;
      if (edge.dto.kind === "concept_concept") {
        ctx.strokeStyle = isActiveEdge ? "#EBD499" : "#9E947F";
        ctx.lineWidth = (isActiveEdge ? 2.2 : 1.35) / Math.max(0.75, this.scale * 0.85);
      } else if (edge.dto.kind === "concept_photo") {
        ctx.strokeStyle = edge.source.dto.kind === "concept"
          ? edge.source.family.color
          : edge.target.family.color;
        ctx.lineWidth = (isActiveEdge ? 1.8 : 1.0) / Math.max(0.75, this.scale * 0.85);
        if (!isActiveEdge) {
          ctx.setLineDash([4, 4]);
        }
      } else {
        ctx.strokeStyle = isActiveEdge ? "#D6B86C" : "#B8AD98";
        ctx.lineWidth = ((isActiveEdge ? 2.0 : 1.05) + edge.dto.weight * 0.8) / Math.max(0.75, this.scale * 0.85);
      }

      ctx.beginPath();
      ctx.moveTo(edge.source.x, edge.source.y);
      ctx.lineTo(edge.target.x, edge.target.y);
      ctx.stroke();
      ctx.restore();

      // 高亮且为照片相似边时标注相似度百分比（沿垂直法线轻微偏移，避免被中心节点圆盘遮挡）
      if (isActiveEdge && edge.dto.kind === "photo_photo" && this.scale >= 0.48) {
        const dx = edge.target.x - edge.source.x;
        const dy = edge.target.y - edge.source.y;
        const len = Math.max(1, Math.hypot(dx, dy));
        const rA = edge.source.radius;
        const rB = edge.target.radius;
        const visibleSpan = len - rA - rB;
        if (visibleSpan >= 22) {
          // 取两圆外缘之间可见线段的中点，而不是圆心中点
          const midDist = rA + visibleSpan * 0.5;
          const t = midDist / len;
          const mx = edge.source.x + dx * t;
          const my = edge.source.y + dy * t;
          const pct = `${Math.round(edge.dto.weight * 100)}%`;
          ctx.save();
          ctx.font = '600 10px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei UI", sans-serif';
          const tw = ctx.measureText(pct).width + 10;
          ctx.fillStyle = "rgba(24, 23, 20, 0.92)";
          this.roundRect(ctx, mx - tw * 0.5, my - 9, tw, 18, 9);
          ctx.fill();
          ctx.strokeStyle = "rgba(214, 184, 108, 0.5)";
          ctx.lineWidth = 0.8;
          ctx.stroke();
          ctx.fillStyle = "#EBD499";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(pct, mx, my + 0.5);
          ctx.restore();
        }
      }
    }

    // 4. 节点绘制（先照片后概念，最后置顶聚焦节点）
    const ordered = [...this.nodes].sort((a, b) => {
      const score = (n: SimNode) =>
        n.dto.id === activeFocus
          ? 4
          : n.dto.id === this.selectedId
            ? 3
            : n.dto.kind === "concept"
              ? 2
              : 1;
      return score(a) - score(b);
    });

    for (const node of ordered) {
      const id = node.dto.id;
      const isFocused = id === activeFocus;
      const isSelected = id === this.selectedId;
      const isNeighbor = activeNeighbors?.has(id) ?? false;
      const isMatch = this.matchedIds.has(id);

      let nodeAlpha = 1;
      if (activeFocus !== null && !isFocused && !isNeighbor) {
        nodeAlpha = 0.18;
      } else if (hasSearch && !isMatch && !isFocused) {
        nodeAlpha = 0.16;
      }

      ctx.save();
      ctx.globalAlpha = nodeAlpha;
      if (node.dto.kind === "concept") {
        this.drawConceptNode(ctx, node, isFocused, isSelected, isMatch);
      } else {
        this.drawPhotoNode(ctx, node, isFocused, isSelected, isMatch);
      }
      ctx.restore();
    }

    ctx.restore();
  }

  private drawConceptNode(
    ctx: CanvasRenderingContext2D,
    node: SimNode,
    isFocused: boolean,
    isSelected: boolean,
    isMatch: boolean
  ) {
    const r = node.radius * (isFocused ? 1.08 : 1);
    const isOrigin = node.dto.id === this.focusId && this.mode !== "overview";

    if (isFocused || isSelected || isOrigin || isMatch) {
      ctx.save();
      ctx.beginPath();
      ctx.arc(node.x, node.y, r + 6, 0, Math.PI * 2);
      ctx.fillStyle = isOrigin ? "rgba(214, 184, 108, 0.22)" : node.family.glow;
      ctx.fill();
      ctx.restore();
    }

    // 主圆盘背景
    ctx.save();
    ctx.beginPath();
    ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
    ctx.fillStyle = "#22201B";
    ctx.fill();

    // 若有代表图，半透明垫底增加真实相册质感
    const url = node.dto.coverThumbUrl;
    if (url) {
      const thumb = this.getThumb(url);
      if (thumb?.status === "loaded") {
        ctx.save();
        ctx.beginPath();
        ctx.arc(node.x, node.y, r - 1.5, 0, Math.PI * 2);
        ctx.clip();
        ctx.globalAlpha *= 0.34;
        this.drawImageCover(ctx, thumb.img, node.x - r, node.y - r, r * 2, r * 2);
        ctx.restore();
      }
    }

    ctx.beginPath();
    ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
    ctx.strokeStyle = isSelected || isOrigin ? "#F3DDA2" : node.family.color;
    ctx.lineWidth = isSelected || isFocused || isOrigin ? 2.6 : 1.75;
    ctx.stroke();

    // 标签文字与数量
    const showText = this.scale >= 0.34 || isFocused || isSelected || isOrigin;
    if (showText) {
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      const fontSize = Math.max(10.5, Math.min(13.5, r * 0.42));
      ctx.font = `700 ${fontSize}px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei UI", sans-serif`;
      ctx.fillStyle = "#FAF6EE";
      ctx.fillText(node.dto.label, node.x, node.y - (node.dto.count > 0 ? 5 : 0));

      if (node.dto.count > 0) {
        ctx.font = '600 10px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei UI", sans-serif';
        ctx.fillStyle = "#D6B86C";
        ctx.fillText(`${node.dto.count}`, node.x, node.y + 9);
      }
    }
    ctx.restore();
  }

  private drawPhotoNode(
    ctx: CanvasRenderingContext2D,
    node: SimNode,
    isFocused: boolean,
    isSelected: boolean,
    isMatch: boolean
  ) {
    const isOrigin = node.dto.id === this.focusId && this.mode !== "overview";
    const r = node.radius * (isFocused ? 1.14 : 1);

    if (isOrigin || isSelected || isFocused || isMatch) {
      ctx.save();
      ctx.beginPath();
      ctx.arc(node.x, node.y, r + 5.5, 0, Math.PI * 2);
      ctx.strokeStyle = isOrigin || isSelected ? "#D6B86C" : "#FAF6EE";
      ctx.lineWidth = 1.6;
      ctx.globalAlpha *= 0.85;
      ctx.stroke();
      ctx.restore();
    }

    ctx.save();
    ctx.beginPath();
    ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
    ctx.fillStyle = "#292620";
    ctx.fill();

    const url = node.dto.coverThumbUrl || node.dto.asset?.thumbUrl;
    const thumb = url ? this.getThumb(url) : undefined;
    if (thumb?.status === "loaded") {
      ctx.save();
      ctx.beginPath();
      ctx.arc(node.x, node.y, r - 1, 0, Math.PI * 2);
      ctx.clip();
      this.drawImageCover(ctx, thumb.img, node.x - r, node.y - r, r * 2, r * 2);
      ctx.restore();
    } else {
      ctx.fillStyle = "#7D7565";
      ctx.beginPath();
      ctx.arc(node.x, node.y, Math.max(3, r * 0.28), 0, Math.PI * 2);
      ctx.fill();
    }

    ctx.beginPath();
    ctx.arc(node.x, node.y, r, 0, Math.PI * 2);
    ctx.strokeStyle = isOrigin
      ? "#D6B86C"
      : isSelected
        ? "#FAF6EE"
        : isFocused
          ? "#EBD499"
          : "rgba(250, 246, 238, 0.28)";
    ctx.lineWidth = isOrigin || isSelected ? 2.6 : 1.4;
    ctx.stroke();

    if ((isFocused || isSelected || isOrigin || isMatch) && this.scale >= 0.45) {
      const label = node.dto.label.length > 18 ? `${node.dto.label.slice(0, 16)}…` : node.dto.label;
      ctx.font = '600 10.5px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei UI", sans-serif';
      const tw = ctx.measureText(label).width + 14;
      const ly = node.y + r + 13;
      ctx.fillStyle = "rgba(24, 23, 20, 0.9)";
      this.roundRect(ctx, node.x - tw * 0.5, ly - 9.5, tw, 19, 9.5);
      ctx.fill();
      ctx.strokeStyle = "rgba(214, 184, 108, 0.4)";
      ctx.lineWidth = 0.8;
      ctx.stroke();
      ctx.fillStyle = "#F7F3E9";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(label, node.x, ly + 0.5);
    }
    ctx.restore();
  }

  private drawImageCover(
    ctx: CanvasRenderingContext2D,
    img: HTMLImageElement,
    x: number,
    y: number,
    w: number,
    h: number
  ) {
    const iw = img.naturalWidth || img.width || 0;
    const ih = img.naturalHeight || img.height || 0;
    if (iw <= 0 || ih <= 0) {
      // SVG data URI 在部分浏览器内 naturalWidth 可能为 0，直接拉伸绘制到目标矩形
      ctx.drawImage(img, x, y, w, h);
      return;
    }
    const scale = Math.max(w / iw, h / ih);
    const sw = w / scale;
    const sh = h / scale;
    const sx = (iw - sw) * 0.5;
    const sy = (ih - sh) * 0.5;
    ctx.drawImage(img, sx, sy, sw, sh, x, y, w, h);
  }

  private roundRect(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    r: number
  ) {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
  }

  private warmThumb(url: string) {
    if (!url || this.thumbCache.has(url)) return;
    if (this.thumbCache.size >= MAX_THUMB_CACHE) {
      let oldestKey: string | null = null;
      let oldestTick = Infinity;
      for (const [k, entry] of this.thumbCache.entries()) {
        if (entry.lastUsed < oldestTick) {
          oldestTick = entry.lastUsed;
          oldestKey = k;
        }
      }
      if (oldestKey) this.thumbCache.delete(oldestKey);
    }

    const img = new Image();
    const entry: ThumbEntry = { img, status: "loading", lastUsed: ++this.thumbTick };
    this.thumbCache.set(url, entry);
    img.onload = () => {
      entry.status = "loaded";
      if (!this.destroyed) this.requestDraw();
    };
    img.onerror = () => {
      entry.status = "error";
    };
    img.src = url;
  }

  private getThumb(url: string): ThumbEntry | undefined {
    let entry = this.thumbCache.get(url);
    if (!entry) {
      this.warmThumb(url);
      entry = this.thumbCache.get(url);
    } else {
      entry.lastUsed = ++this.thumbTick;
    }
    return entry;
  }

  private screenToWorld(sx: number, sy: number) {
    return {
      x: (sx - this.width * 0.5 - this.tx) / this.scale,
      y: (sy - this.height * 0.5 - this.ty) / this.scale
    };
  }

  private hitTest(sx: number, sy: number): SimNode | null {
    const world = this.screenToWorld(sx, sy);
    for (let i = this.nodes.length - 1; i >= 0; i -= 1) {
      const n = this.nodes[i];
      const dx = world.x - n.x;
      const dy = world.y - n.y;
      const hitR = n.radius + 4 / Math.max(0.5, this.scale);
      if (dx * dx + dy * dy <= hitR * hitR) {
        return n;
      }
    }
    return null;
  }

  private getCanvasOffset(e: MouseEvent | WheelEvent): { x: number; y: number } {
    const rect = this.canvas.getBoundingClientRect();
    return { x: e.clientX - rect.left, y: e.clientY - rect.top };
  }

  private onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    this.targetCamera = null;
    const pos = this.getCanvasOffset(e);
    this.pointerDownPos = pos;
    this.pointerLastPos = pos;
    this.pointerMoved = false;

    const hit = this.hitTest(pos.x, pos.y);
    if (hit) {
      this.pointerAction = "drag";
      this.draggedNode = hit;
      hit.pinned = true;
    } else {
      this.pointerAction = "pan";
      this.draggedNode = null;
    }
    this.canvas.setPointerCapture?.(e.pointerId);
  };

  private onPointerMove = (e: PointerEvent) => {
    const pos = this.getCanvasOffset(e);
    const dx = pos.x - this.pointerLastPos.x;
    const dy = pos.y - this.pointerLastPos.y;
    this.pointerLastPos = pos;

    if (
      Math.hypot(pos.x - this.pointerDownPos.x, pos.y - this.pointerDownPos.y) > 4
    ) {
      this.pointerMoved = true;
    }

    if (this.pointerAction === "drag" && this.draggedNode) {
      const world = this.screenToWorld(pos.x, pos.y);
      this.draggedNode.x = world.x;
      this.draggedNode.y = world.y;
      this.draggedNode.vx = 0;
      this.draggedNode.vy = 0;
      this.alpha = Math.max(this.alpha, 0.22);
      this.ensureLoop();
      return;
    }

    if (this.pointerAction === "pan") {
      this.tx += dx;
      this.ty += dy;
      this.requestDraw();
      return;
    }

    const hit = this.hitTest(pos.x, pos.y);
    const nextHover = hit?.dto.id ?? null;
    if (nextHover !== this.hoveredId) {
      this.hoveredId = nextHover;
      this.canvas.style.cursor = hit ? "pointer" : "grab";
      this.callbacks.onHover?.(hit?.dto ?? null);
      this.requestDraw();
    }
  };

  private onPointerUp = (e: PointerEvent) => {
    if (this.pointerAction === "none") return;
    const pos = this.getCanvasOffset(e);

    if (this.draggedNode) {
      this.draggedNode.pinned = false;
    }

    if (!this.pointerMoved) {
      const hit = this.hitTest(pos.x, pos.y);
      const nextId = hit?.dto.id ?? null;
      this.selectedId = nextId;
      this.callbacks.onSelect?.(hit?.dto ?? null);
      this.requestDraw();
    }

    this.pointerAction = "none";
    this.draggedNode = null;
    this.canvas.releasePointerCapture?.(e.pointerId);
  };

  private onDoubleClick = (e: MouseEvent) => {
    const pos = this.getCanvasOffset(e);
    const hit = this.hitTest(pos.x, pos.y);
    if (hit) {
      this.callbacks.onExplore?.(hit.dto);
    }
  };

  private onWheel = (e: WheelEvent) => {
    e.preventDefault();
    this.targetCamera = null;
    const pos = this.getCanvasOffset(e);
    const worldBefore = this.screenToWorld(pos.x, pos.y);
    const zoomFactor = Math.exp(-e.deltaY * 0.0018);
    const nextScale = Math.max(0.24, Math.min(3.4, this.scale * zoomFactor));

    this.scale = nextScale;
    this.tx = pos.x - this.width * 0.5 - worldBefore.x * nextScale;
    this.ty = pos.y - this.height * 0.5 - worldBefore.y * nextScale;
    this.callbacks.onZoomChange?.(this.scale);
    this.requestDraw();
  };

  private bindEvents() {
    this.canvas.addEventListener("pointerdown", this.onPointerDown);
    window.addEventListener("pointermove", this.onPointerMove);
    window.addEventListener("pointerup", this.onPointerUp);
    this.canvas.addEventListener("dblclick", this.onDoubleClick);
    this.canvas.addEventListener("wheel", this.onWheel, { passive: false });
  }

  private unbindEvents() {
    this.canvas.removeEventListener("pointerdown", this.onPointerDown);
    window.removeEventListener("pointermove", this.onPointerMove);
    window.removeEventListener("pointerup", this.onPointerUp);
    this.canvas.removeEventListener("dblclick", this.onDoubleClick);
    this.canvas.removeEventListener("wheel", this.onWheel);
  }
}
