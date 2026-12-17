/**
 * Where each point of a night's map sits: a star chart with the person at the
 * centre, their preferences close in, the projects on a ring around them, and
 * each project's chats inside the ring, its pages and facts out beyond it.
 *
 * The layout is a d3 force simulation run to rest before anything is drawn, so
 * the chart is still when it appears and the same night always looks the same.
 */
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type SimulationLinkDatum, type SimulationNodeDatum } from "d3-force";
import type { DreamMap, MapLink, MapNode } from "../api";

export const MAP_W = 760;
export const MAP_H = 540;
export const CX = MAP_W / 2;
export const CY = MAP_H / 2;
/** The projects' ring, an ellipse because the chart is wider than tall. */
export const RING = { rx: 236, ry: 158 };
const MARGIN = 26;

export interface Placed extends MapNode {
  x: number;
  y: number;
  /** Links touching it. */
  degree: number;
  /** Steps from "you", for the order the chart is engraved in. */
  depth: number;
  /** The glyph's radius. */
  r: number;
}

export interface PlacedLink extends MapLink {
  a: Placed;
  b: Placed;
  /** Path data: straight for where-it-came-from, an arc for echoes. */
  d: string;
  /** The arc's control point, for glints that travel along it. */
  c: { x: number; y: number } | null;
}

export interface Layout {
  nodes: Placed[];
  links: PlacedLink[];
  byId: Map<string, Placed>;
  /** Where "you" and the ring ended up once the chart was fitted to the plate. */
  frame: { cx: number; cy: number; rx: number; ry: number };
}

/** How far each kind sits from its project's place on the ring, outward positive. */
const OFFSET: Record<MapNode["kind"], number> = {
  you: 0,
  memory: 0,
  "old-memory": 0,
  chat: -70,
  project: 0,
  page: 62,
  known: 104,
  fact: 122,
};

const LINK_LENGTH: Record<MapLink["kind"], number> = {
  from: 46,
  filed: 24,
  in: 36,
  about: 40,
  changes: 26,
  echo: 80,
  bridge: 120,
};

export function radiusOf(kind: MapNode["kind"], degree: number): number {
  switch (kind) {
    case "you":
      return 9;
    case "project":
      return 15 + Math.min(5, degree * 0.45);
    case "fact":
      return 4.8 + Math.min(2.6, degree * 0.7);
    case "memory":
      return 5.5;
    case "page":
      return 5;
    case "chat":
      return 3.8;
    default:
      return 3;
  }
}

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

type SimNode = Placed & SimulationNodeDatum;
type SimLink = SimulationLinkDatum<SimNode> & { kind: MapLink["kind"] };

export function layout(map: DreamMap): Layout {
  const degree = new Map<string, number>();
  for (const l of map.links) {
    degree.set(l.source, (degree.get(l.source) ?? 0) + 1);
    degree.set(l.target, (degree.get(l.target) ?? 0) + 1);
  }

  // Projects on the ring, in a steady order, the first at the top.
  const projects = map.nodes.filter((n) => n.kind === "project").sort((a, b) => a.label.localeCompare(b.label));
  const angleOf = new Map<string, number>();
  projects.forEach((p, i) => {
    const turn = projects.length === 1 ? -Math.PI / 2 : -Math.PI / 2 + (i / projects.length) * Math.PI * 2;
    angleOf.set(p.projectId ?? p.id, turn);
  });

  // Preferences sit either side of you, their words reading outward.
  const prefs = map.nodes.filter((n) => n.kind === "memory");
  const prefAt = new Map<string, { x: number; y: number }>();
  prefs.forEach((m, i) => {
    const side = i % 2 === 0 ? 1 : -1;
    const row = Math.floor(i / 2);
    const rows = Math.ceil(prefs.length / 2);
    const y = CY + (row - (rows - 1) / 2) * 30 + (side < 0 ? 14 : -14) * (prefs.length > 1 ? 1 : 0);
    prefAt.set(m.id, { x: CX + side * (58 + row * 10), y });
  });

  // Each project's pages, facts and chats fan out across its side of the chart.
  const fan = new Map<string, number>();
  const groups = new Map<string, MapNode[]>();
  for (const n of map.nodes) {
    if (n.projectId == null || n.kind === "project") continue;
    const key = `${n.projectId}|${n.kind === "known" ? "fact" : n.kind}`;
    groups.set(key, [...(groups.get(key) ?? []), n]);
  }
  for (const [key, list] of groups) {
    const spread = key.endsWith("|chat") ? 1.0 : key.endsWith("|page") ? 1.5 : 2.0;
    list.forEach((n, i) => fan.set(n.id, list.length === 1 ? 0 : (i / (list.length - 1) - 0.5) * spread));
  }

  const anchor = (n: MapNode): { x: number; y: number } => {
    if (n.kind === "you") return { x: CX, y: CY };
    const pref = prefAt.get(n.id);
    if (pref) return pref;
    const angle = n.projectId != null ? angleOf.get(n.projectId) : undefined;
    if (angle === undefined) {
      // Outside every project: close about the centre, steady per id.
      const a = ((hash(n.id) % 360) / 360) * Math.PI * 2;
      const k = n.kind === "old-memory" ? 0.3 : 0.45;
      return { x: CX + Math.cos(a) * RING.rx * k, y: CY + Math.sin(a) * RING.ry * k };
    }
    const px = CX + Math.cos(angle) * RING.rx;
    const py = CY + Math.sin(angle) * RING.ry;
    const out = OFFSET[n.kind] ?? 0;
    // Outward along the line from the centre, turned by its place in the fan.
    let turn = fan.get(n.id) ?? 0;
    // Under a lower planet sits its name: lean that planet's outer fan away from straight down.
    if (out > 0 && py > CY + 20 && Math.abs(px - CX) > 40) {
      const down = Math.PI / 2 - angle;
      if (Math.abs(down - turn) < 0.45) turn += down - turn > 0 ? -0.45 : 0.45;
    }
    const dx = px - CX;
    const dy = py - CY;
    const len = Math.hypot(dx, dy) || 1;
    const sign = out < 0 ? -1 : 1;
    const ux = (dx / len) * sign;
    const uy = (dy / len) * sign;
    const rx = ux * Math.cos(turn) - uy * Math.sin(turn);
    const ry = ux * Math.sin(turn) + uy * Math.cos(turn);
    // The chart is wider than tall, so fans open sideways more than up and down.
    return { x: px + rx * Math.abs(out) * 1.15, y: py + ry * Math.abs(out) * 0.9 };
  };

  const nodes: SimNode[] = map.nodes.map((n) => {
    const a = anchor(n);
    const jitter = (hash(n.id) % 1000) / 1000 - 0.5;
    const d = degree.get(n.id) ?? 0;
    const sim: SimNode = {
      ...n,
      degree: d,
      depth: 0,
      r: radiusOf(n.kind, d),
      x: a.x + jitter * 30,
      y: a.y - jitter * 20,
    };
    if (n.kind === "you" || n.kind === "project" || n.kind === "memory") {
      sim.fx = a.x;
      sim.fy = a.y;
    }
    return sim;
  });
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const anchors = new Map(nodes.map((n) => [n.id, anchor(n)]));

  const simLinks: SimLink[] = map.links
    .filter((l) => byId.has(l.source) && byId.has(l.target))
    .map((l) => ({ source: l.source, target: l.target, kind: l.kind }));

  forceSimulation<SimNode>(nodes)
    .randomSource(() => 0.5)
    .force(
      "link",
      forceLink<SimNode, SimLink>(simLinks)
        .id((n) => n.id)
        .distance((l) => LINK_LENGTH[l.kind] ?? 40)
        .strength((l) => (l.kind === "echo" || l.kind === "bridge" ? 0.015 : l.kind === "in" ? 0.12 : 0.5)),
    )
    .force("charge", forceManyBody<SimNode>().strength((n) => (n.kind === "fact" || n.kind === "known" ? -46 : -30)).distanceMax(140))
    .force("x", forceX<SimNode>((n) => anchors.get(n.id)!.x).strength((n) => (n.kind === "old-memory" ? 0.2 : n.kind === "fact" || n.kind === "known" ? 0.16 : 0.1)))
    .force("y", forceY<SimNode>((n) => anchors.get(n.id)!.y).strength((n) => (n.kind === "old-memory" ? 0.2 : n.kind === "fact" || n.kind === "known" ? 0.16 : 0.1)))
    .force("collide", forceCollide<SimNode>((n) => n.r + (n.kind === "project" ? 18 : n.kind === "memory" ? 12 : n.kind === "page" ? 13 : 8)).iterations(3))
    .stop()
    .tick(360);

  // Fit the chart to the plate: centre what was drawn and let it fill the
  // space, leaving room for labels at the edges.
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (const n of nodes) {
    const padX = n.kind === "project" ? n.r + 128 : n.kind === "page" ? 50 : n.r + 4;
    const padY = n.r + 8;
    x0 = Math.min(x0, (n.x ?? CX) - padX);
    x1 = Math.max(x1, (n.x ?? CX) + padX);
    y0 = Math.min(y0, (n.y ?? CY) - padY);
    y1 = Math.max(y1, (n.y ?? CY) + padY);
  }
  const k = Math.min((MAP_W - 2 * MARGIN) / (x1 - x0), (MAP_H - 2 * MARGIN) / (y1 - y0), 1.3);
  const ox = MAP_W / 2 - ((x0 + x1) / 2) * k;
  const oy = MAP_H / 2 - ((y0 + y1) / 2) * k;
  for (const n of nodes) {
    n.x = Math.max(MARGIN + n.r, Math.min(MAP_W - MARGIN - n.r, (n.x ?? CX) * k + ox));
    n.y = Math.max(MARGIN + n.r, Math.min(MAP_H - MARGIN - n.r, (n.y ?? CY) * k + oy));
  }
  const frame = { cx: CX * k + ox, cy: CY * k + oy, rx: RING.rx * k, ry: RING.ry * k };

  // Depth from the person, breadth first, for the engraving order.
  const adj = new Map<string, string[]>();
  for (const l of simLinks) {
    const s = typeof l.source === "object" ? (l.source as SimNode).id : String(l.source);
    const t = typeof l.target === "object" ? (l.target as SimNode).id : String(l.target);
    if (l.kind === "echo" || l.kind === "bridge") continue;
    adj.set(s, [...(adj.get(s) ?? []), t]);
    adj.set(t, [...(adj.get(t) ?? []), s]);
  }
  const start = byId.get("you") ? ["you"] : nodes.slice(0, 1).map((n) => n.id);
  const depth = new Map(start.map((s) => [s, 0]));
  const queue = [...start];
  while (queue.length) {
    const cur = queue.shift()!;
    for (const next of adj.get(cur) ?? []) {
      if (!depth.has(next)) {
        depth.set(next, depth.get(cur)! + 1);
        queue.push(next);
      }
    }
  }
  const deepest = Math.max(0, ...depth.values());
  for (const n of nodes) n.depth = depth.get(n.id) ?? deepest + 1;

  const links: PlacedLink[] = map.links
    .filter((l) => byId.has(l.source) && byId.has(l.target))
    .map((l) => {
      const a = byId.get(l.source)!;
      const b = byId.get(l.target)!;
      if (l.kind !== "echo" && l.kind !== "bridge") {
        return { ...l, a, b, c: null, d: `M${f(a.x)} ${f(a.y)}L${f(b.x)} ${f(b.y)}` };
      }
      // An arc that bows away from the centre, so threads read as orbits.
      const mx = (a.x + b.x) / 2;
      const my = (a.y + b.y) / 2;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const len = Math.hypot(dx, dy) || 1;
      let nx = -dy / len;
      let ny = dx / len;
      if ((mx - frame.cx) * nx + (my - frame.cy) * ny < 0) {
        nx = -nx;
        ny = -ny;
      }
      const bow = Math.min(70, len * 0.24);
      const c = { x: mx + nx * bow, y: my + ny * bow };
      return { ...l, a, b, c, d: `M${f(a.x)} ${f(a.y)}Q${f(c.x)} ${f(c.y)} ${f(b.x)} ${f(b.y)}` };
    });

  return { nodes, links, byId, frame };
}

const f = (n: number) => (Math.round(n * 10) / 10).toString();

/** A point along a link at t in 0..1, for glints. */
export function along(l: PlacedLink, t: number): { x: number; y: number } {
  if (!l.c) return { x: l.a.x + (l.b.x - l.a.x) * t, y: l.a.y + (l.b.y - l.a.y) * t };
  const u = 1 - t;
  return {
    x: u * u * l.a.x + 2 * u * t * l.c.x + t * t * l.b.x,
    y: u * u * l.a.y + 2 * u * t * l.c.y + t * t * l.b.y,
  };
}

/** Everything one step from a point, and the point itself. */
export function neighbours(lay: Layout, id: string): Set<string> {
  const out = new Set([id]);
  for (const l of lay.links) {
    if (l.source === id) out.add(l.target);
    if (l.target === id) out.add(l.source);
  }
  return out;
}

/** A sentence for the chart, for screen readers and the caption. */
export function describe(map: DreamMap): { bridges: number; echoes: number; facts: number; chats: number; preferences: number } {
  return {
    bridges: map.links.filter((l) => l.kind === "bridge").length,
    echoes: map.links.filter((l) => l.kind === "echo").length,
    facts: map.nodes.filter((n) => n.kind === "fact").length,
    chats: map.nodes.filter((n) => n.kind === "chat").length,
    preferences: map.nodes.filter((n) => n.kind === "memory").length,
  };
}
