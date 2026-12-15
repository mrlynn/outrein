/**
 * Spot plates: small engravings for empty screens, drawn in the same hand as
 * the landscape plates in engrave.ts. Each sits on a hatched mound that fades
 * out at both ends, like a vignette printed in the margin of a field guide.
 */
import { Batch, rng, union, type Plate, type Stroke } from "./engrave";

/**
 * `tree` (a lone oak: an empty Library), `path` (a road to the sunrise: an
 * empty project or Welcome), `lantern` (a hanging lamp: no model yet, or an
 * empty Dream Journal).
 */
export type Vignette = "tree" | "path" | "lantern";

const W = 240;
const H = 150;

type Pt = [number, number];

/** Spans where a horizontal line at `y` is inside any of the circles. */
function circleSpans(circles: { x: number; y: number; r: number }[], y: number) {
  return union(
    circles.map((c) => {
      const dy = y - c.y;
      if (Math.abs(dy) >= c.r) return [0, 0] as [number, number];
      const hw = Math.sqrt(c.r * c.r - dy * dy);
      return [c.x - hw, c.x + hw] as [number, number];
    }),
  );
}

/** Takes `cut` spans out of `spans`. */
function minus(spans: [number, number][], cut: [number, number][]): [number, number][] {
  let out = spans;
  for (const [c0, c1] of cut) {
    out = out.flatMap(([a, b]) => {
      if (c1 <= a || c0 >= b) return [[a, b] as [number, number]];
      const parts: [number, number][] = [];
      if (c0 > a) parts.push([a, c0]);
      if (c1 < b) parts.push([c1, b]);
      return parts;
    });
  }
  return out;
}

/** Horizontal hatch strokes over spans, broken where a burin would skip. */
function hatchRow(b: Batch, r: () => number, layer: Stroke["layer"], y: number, spans: [number, number][], width: number, opacity = 0.9) {
  for (const [a, c] of spans) {
    let x = a;
    while (x < c - 1) {
      const end = Math.min(c, x + 8 + r() * 30);
      if (r() > 0.1) b.line(layer, [[x, y], [end, y]], width, opacity);
      x = end + 1.5 + r() * 3;
    }
  }
}

/** The mound under every spot plate: a ridge with hatching that tapers away. */
function mound(b: Batch, r: () => number, top: (x: number) => number, keepOut: (y: number) => [number, number][] = () => []) {
  const x0 = 18;
  const x1 = W - 18;
  const fade = (x: number) => 1 - Math.pow(Math.abs(((x - x0) / (x1 - x0) - 0.5) * 2), 2.4);
  let ridge: Pt[] = [];
  for (let x = x0; x <= x1; x += 2) {
    if (fade(x) < 0.18) {
      b.line("land", ridge, 1);
      ridge = [];
    } else ridge.push([x, top(x)]);
  }
  b.line("land", ridge, 1);
  for (let k = 1; k < 16; k++) {
    const off = Math.pow(k, 1.15) * 2.1;
    let seg: Pt[] = [];
    for (let x = x0; x <= x1; x += 2) {
      const y = top(x) + off;
      const inside = fade(x) > 0.25 + k * 0.045 && !keepOut(y).some(([a, c]) => x > a && x < c);
      if (!inside || (k % 2 === 1 && x % 7 < 2)) {
        b.line("land", seg, 0.5, 0.85);
        seg = [];
      } else seg.push([x, y]);
    }
    b.line("land", seg, 0.5, 0.85);
  }
  // A few tufts of grass along the ridge.
  for (let i = 0; i < 9; i++) {
    const x = x0 + 30 + r() * (x1 - x0 - 60);
    const y = top(x);
    for (let j = -1; j <= 1; j++) b.line("trees", [[x + j * 1.6, y], [x + j * 3.2, y - 3 - r() * 3]], 0.55);
  }
}

function tree(b: Batch, r: () => number) {
  const top = (x: number) => 122 - 10 * Math.exp(-Math.pow((x - W / 2) / 55, 2));
  const cx = W / 2 + 4;
  const ground = top(cx);
  // Trunk: two lines that flare at the root, then a few limbs into the crown.
  const trunk = (side: number): Pt[] => [
    [cx + side * 7, ground + 1],
    [cx + side * 4.2, ground - 10],
    [cx + side * 3.6, ground - 26],
    [cx + side * 5, ground - 38],
  ];
  b.line("land", trunk(-1), 1.1);
  b.line("land", trunk(1), 1.1);
  for (let y = ground - 36; y < ground; y += 2.2) b.line("land", [[cx + 0.5, y], [cx + 3.8, y + 0.6]], 0.5);
  b.line("land", [[cx - 3, ground - 34], [cx - 14, ground - 50], [cx - 22, ground - 56]], 0.8);
  b.line("land", [[cx + 3, ground - 33], [cx + 15, ground - 48], [cx + 24, ground - 52]], 0.8);
  b.line("land", [[cx, ground - 38], [cx + 1, ground - 60]], 0.8);
  // Crown: overlapping lobes, outlined where they show and hatched on the shaded side.
  const lobes: { x: number; y: number; r: number }[] = [];
  const crownY = ground - 66;
  for (let i = 0; i < 11; i++) {
    const a = (i / 11) * Math.PI * 2 + r() * 0.3;
    const d = i === 0 ? 0 : 20 + r() * 10;
    lobes.push({ x: cx + Math.cos(a) * d * 1.35, y: crownY + Math.sin(a) * d * 0.72, r: 15 + r() * 7 });
  }
  lobes.push({ x: cx, y: crownY, r: 26 });
  for (const p of lobes) {
    let seg: Pt[] = [];
    for (let a = 0; a <= Math.PI * 2 + 0.01; a += 0.07) {
      const x = p.x + Math.cos(a) * p.r;
      const y = p.y - Math.sin(a) * p.r;
      const inside = lobes.some((q) => q !== p && Math.hypot(x - q.x, y - q.y) < q.r - 0.4);
      if (inside) {
        b.line("trees", seg, 0.9);
        seg = [];
      } else seg.push([x, y]);
    }
    b.line("trees", seg, 0.9);
  }
  const lo = Math.min(...lobes.map((p) => p.y - p.r));
  const hi = Math.max(...lobes.map((p) => p.y + p.r));
  for (let y = lo + 2; y < hi; y += 2.1) {
    const t = (y - lo) / (hi - lo);
    // Light comes from the upper left: shade starts right of a line that slides left as it goes down.
    const from = cx + 30 - t * 70;
    const spans = circleSpans(lobes, y)
      .map(([a, c]) => [Math.max(a + 1.5, from + (r() - 0.5) * 8), c - 1.5] as [number, number])
      .filter(([a, c]) => c > a);
    hatchRow(b, r, "trees", y, spans, 0.5);
  }
  // Leaf stipple on the lit side.
  for (let i = 0; i < 46; i++) {
    const p = lobes[Math.floor(r() * lobes.length)];
    const a = r() * Math.PI * 2;
    const d = r() * p.r * 0.85;
    b.dot("trees", p.x + Math.cos(a) * d, p.y + Math.sin(a) * d, 0.5 + r() * 0.5, 0.8);
  }
  mound(b, r, top, (y) => (y < ground + 3 ? [[cx - 8, cx + 8]] : []));
  // Two birds, far off.
  for (const [bx, by, s] of [
    [58, 36, 4],
    [70, 28, 3],
  ]) {
    b.line("sky", [[bx - s, by - 1], [bx - s / 3, by - s / 2], [bx, by]], 0.6);
    b.line("sky", [[bx, by], [bx + s / 3, by - s / 2], [bx + s, by - 1]], 0.6);
  }
}

function path(b: Batch, r: () => number) {
  const horizon = 84;
  const sx = W / 2 + 18;
  const sr = 15;
  // The sun on the horizon, with a short fan of rays.
  for (let i = 0; i < 31; i++) {
    const a = Math.PI * (0.06 + (0.88 * i) / 30);
    const r0 = sr * 1.35;
    const r1 = sr * (2 + r() * 0.9 + (i % 2 ? 0 : 0.5));
    b.line("rays", [[sx + Math.cos(a) * r0, horizon - Math.sin(a) * r0], [sx + Math.cos(a) * r1, horizon - Math.sin(a) * r1]], 0.55, 0.85);
  }
  b.arc("sun", sx, horizon, sr, 0, Math.PI, 1.1);
  for (let y = -sr + 2; y < -0.5; y += 2.2) {
    const hw = Math.sqrt(sr * sr - y * y);
    b.line("sun", [[sx - hw, horizon + y], [sx + hw, horizon + y]], 0.5, 0.85);
  }
  // Far hills either side of the sun.
  const hill = (x: number) => horizon - 9 * Math.sin(((x - 20) / (W - 40)) * Math.PI * 2.2 + 0.4) * Math.sin(((x - 20) / (W - 40)) * Math.PI);
  let ridge: Pt[] = [];
  for (let x = 24; x <= W - 24; x += 2) {
    const y = Math.min(hill(x), horizon);
    if (Math.abs(x - sx) < sr + 1 && y >= horizon - 0.1) {
      b.line("land", ridge, 0.9);
      ridge = [];
    } else ridge.push([x, y]);
  }
  b.line("land", ridge, 0.9);
  for (let y = horizon - 7; y < horizon; y += 1.8) {
    const spans: [number, number][] = [];
    let start: number | null = null;
    for (let x = 24; x <= W - 24; x += 1) {
      const inside = hill(x) < y && Math.abs(x - sx) > sr + 2;
      if (inside && start === null) start = x;
      if (!inside && start !== null) {
        spans.push([start, x]);
        start = null;
      }
    }
    if (start !== null) spans.push([start, W - 24]);
    hatchRow(b, r, "land", y, spans, 0.45, 0.8);
  }
  // The path: two edges that wind from the foreground to a point under the sun.
  const edge = (side: number) => (y: number) => {
    const t = (y - horizon) / (H - 6 - horizon);
    const centre = sx + (W / 2 - 30 - sx) * t + Math.sin(t * Math.PI * 1.6) * 16 * t;
    return centre + side * (1 + t * t * 26);
  };
  const left = edge(-1);
  const right = edge(1);
  const pl: Pt[] = [];
  const pr: Pt[] = [];
  for (let y = horizon + 1; y <= H - 6; y += 2) {
    pl.push([left(y), y]);
    pr.push([right(y), y]);
  }
  b.line("land", pl, 0.9);
  b.line("land", pr, 0.9);
  // Fields: horizontal hatching that thins toward the horizon, kept off the path.
  for (let y = horizon + 3; y < H - 4; y += 1.6 + ((y - horizon) / (H - horizon)) * 2.4) {
    if (r() < 0.12) continue;
    const t = (y - horizon) / (H - horizon);
    const half = (W / 2 - 18) * (0.55 + t * 0.45);
    let spans: [number, number][] = [[W / 2 - half, W / 2 + half]];
    spans = minus(spans, [[left(y) - 2, right(y) + 2]]);
    spans = spans
      .map(([a, c]) => {
        const keepA = a + (r() * 12 + (1 - t) * 26);
        const keepC = c - (r() * 12 + (1 - t) * 26);
        return [keepA, keepC] as [number, number];
      })
      .filter(([a, c]) => c > a);
    hatchRow(b, r, "land", y, spans, 0.45, 0.75 + Math.round(t * 3) * 0.05);
  }
  // A small tree on the left bank.
  const tx = 52;
  const ty = horizon + 22;
  b.line("trees", [[tx, ty], [tx, ty - 9]], 0.8);
  for (let i = 0; i < 18; i++) b.dot("trees", tx + (r() - 0.5) * 12, ty - 14 + (r() - 0.5) * 10, 0.9 + r() * 1.2, 0.9);
}

function lantern(b: Batch, r: () => number) {
  const cx = W / 2;
  // The bracket: a post on the left with an arm reaching over.
  const postX = cx - 46;
  const armY = 20;
  b.line("land", [[postX, armY - 4], [postX, H - 18]], 1.1);
  b.line("land", [[postX + 3, armY - 2], [postX + 3, H - 18]], 0.6, 0.85);
  for (let y = armY; y < H - 20; y += 2.4) b.line("land", [[postX + 0.5, y], [postX + 2.5, y + 0.5]], 0.45, 0.8);
  b.line("land", [[postX, armY], [cx + 6, armY]], 1.1);
  b.line("land", [[postX + 4, armY + 12], [postX + 18, armY]], 0.8);
  b.arc("land", cx, armY + 4, 4, -Math.PI / 2, Math.PI, 0.9);
  // The lamp: cap, glass and base.
  const capTop = armY + 12;
  const bodyTop = capTop + 10;
  const bodyBot = bodyTop + 34;
  const half = 13;
  b.line("land", [[cx, armY + 8], [cx, capTop]], 0.8);
  b.arc("land", cx, capTop - 1.5, 2.6, 0, Math.PI * 2, 0.8);
  b.line("land", [[cx - 6, capTop], [cx - half - 4, bodyTop], [cx + half + 4, bodyTop], [cx + 6, capTop], [cx - 6, capTop]], 1);
  for (let y = capTop + 2; y < bodyTop; y += 1.7) {
    const t = (y - capTop) / (bodyTop - capTop);
    const hw = 6 + (half + 4 - 6) * t;
    b.line("land", [[cx + hw * 0.1, y], [cx + hw - 1, y]], 0.5);
  }
  const body: Pt[] = [
    [cx - half, bodyTop],
    [cx + half, bodyTop],
    [cx + half - 3, bodyBot],
    [cx - half + 3, bodyBot],
  ];
  b.line("land", [...body, body[0]], 1);
  b.line("land", [[cx, bodyTop], [cx, bodyBot]], 0.55, 0.8);
  b.line("land", [[cx - half - 1, bodyBot], [cx + half + 1, bodyBot], [cx + half - 2, bodyBot + 5], [cx - half + 2, bodyBot + 5], [cx - half - 1, bodyBot]], 1);
  // The flame.
  b.line("sun", [[cx, bodyBot - 7], [cx - 3, bodyBot - 13], [cx, bodyBot - 22], [cx + 3, bodyBot - 13], [cx, bodyBot - 7]], 0.9);
  b.line("sun", [[cx, bodyBot - 10], [cx, bodyBot - 17]], 0.6);
  // Shade on the right pane.
  for (let y = bodyTop + 2; y < bodyBot - 1; y += 2.2) {
    const t = (y - bodyTop) / (bodyBot - bodyTop);
    b.line("land", [[cx + 6, y], [cx + half - 1.5 - t * 3, y]], 0.45, 0.85);
  }
  // Glow: a ring of short rays that stops short of the lamp.
  const gy = (bodyTop + bodyBot) / 2;
  const inLamp = (x: number, y: number) => x > cx - half - 6 && x < cx + half + 6 && y > capTop - 5 && y < bodyBot + 9;
  for (let i = 0; i < 44; i++) {
    const a = (i / 44) * Math.PI * 2 + (r() - 0.5) * 0.05;
    const r0 = 26 + r() * 3;
    const r1 = r0 + 8 + r() * 12 + (i % 3 === 0 ? 8 : 0);
    const p0: Pt = [cx + Math.cos(a) * r0, gy - Math.sin(a) * r0 * 0.95];
    const p1: Pt = [cx + Math.cos(a) * r1, gy - Math.sin(a) * r1 * 0.95];
    if (inLamp(...p0) || p0[0] < postX + 6 || p1[1] < armY + 4) continue;
    b.line("glow", [p0, p1], 0.5, 0.75);
  }
  const top = (x: number) => H - 18 + 3 * Math.exp(-Math.pow((x - postX) / 30, 2)) * -1;
  mound(b, r, top, (y) => (y < top(postX) + 3 ? [[postX - 2, postX + 5]] : []));
}

/** Draws a spot plate. The same kind and seed always draw the same picture. */
export function vignette(kind: Vignette, seed = 5): Plate {
  const r = rng(seed);
  const b = new Batch();
  if (kind === "tree") tree(b, r);
  else if (kind === "path") path(b, r);
  else lantern(b, r);
  const focus = kind === "path" ? { x: W / 2 + 18, y: 84 } : { x: W / 2, y: 60 };
  return { width: W, height: H, focus, strokes: b.strokes() };
}

/** Exposed for tests. */
export const _internal = { circleSpans, minus };
