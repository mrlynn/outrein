/**
 * The long plate: one engraved land, much wider than the window, cut into
 * depth bands that slide past each other at different speeds.
 *
 * Every band repeats seamlessly over its own `period` (its ridges are sums of
 * sines with whole numbers of waves per period), so the view can drift forever
 * without a seam. Nearer bands knock out (fill with paper) everything below
 * their ridge, so they hide the farther bands the way the land in a single
 * plate hides itself.
 *
 * Drawn in the same hand as engrave.ts: hatch rows that follow the ridge,
 * sparse on slopes that face the light, dense on slopes that face away.
 */
import { bank, bough, wavelets } from "./landDetail";
import { Batch, cloud, rng, type Stroke } from "./engrave";

export type TimeOfDay = "dawn" | "day" | "dusk" | "night";
export type Weather = "clear" | "rain" | "mist" | "snow";
export type Season = "winter" | "spring" | "summer" | "autumn";
/** Places along the near band that the view can come to rest on. */
export type Landmark = "windmill" | "fields" | "orchard" | "village" | "bridge" | "harbor" | "lighthouse" | "gate" | "wood";

/** The window onto the land, in plate units. */
export const VIEW_W = 1000;
export const VIEW_H = 300;

type Pt = [number, number];

export type BandId = "sky" | "clouds" | "far" | "mid" | "mist" | "near" | "fore";

export interface Band {
  id: BandId;
  /** Width after which the band repeats. */
  period: number;
  /** How fast the band moves against the near band's 1. */
  depth: number;
  strokes: Stroke[];
}

/** Animated things on the near band, placed in band units. */
export interface Actors {
  sailHub: Pt;
  chimneys: Pt[];
  boat: Pt;
  lamp: Pt;
}

export interface Land {
  time: TimeOfDay;
  season: Season;
  bands: Band[];
  canopy: Stroke[];
  actors: Actors;
  /** Where each landmark sits on the near band. */
  landmarks: Record<Landmark, number>;
  /** Sun or moon centre, in view units (the sky does not move). */
  focus: Pt;
}

export const NEAR_PERIOD = 4800;

export const LANDMARKS: Record<Landmark, number> = {
  windmill: 420,
  fields: 760,
  orchard: 1150,
  village: 1600,
  bridge: 2100,
  harbor: 2780,
  lighthouse: 3140,
  gate: 3620,
  wood: 4200,
};

/** A periodic ridge: `base` minus a few whole-number sine waves over `period`. */
function ridge(period: number, base: number, amp: number, waves: number[], r: () => number) {
  const parts = waves.map((k, i) => ({ k, a: (i === 0 ? 1 : 0.55 / i) * (0.7 + r() * 0.6), p: r() * Math.PI * 2 }));
  const norm = parts.reduce((s, q) => s + q.a, 0);
  return (x: number) => base - (amp / norm) * parts.reduce((s, q) => s + q.a * Math.sin((2 * Math.PI * q.k * x) / period + q.p), 0);
}

interface HatchOpts {
  /** +1: light from the left, so right-facing slopes are shaded. -1: from the right. 0: night. */
  light: number;
  /** Rows stop here. */
  floor: number;
  weight?: number;
  opacity?: number;
  ridgeWeight?: number;
  /** Spacing multiplier for the hatch rows. */
  spread?: number;
  /** Leaves out points drawn some other way, such as water. */
  skip?: (x: number, y: number) => boolean;
  /** Snow on the ground: the land goes white and only the steepest shade keeps its lines. */
  snow?: boolean;
  /** No hatching above this line at x: snow on the peaks. */
  cap?: (x: number) => number;
  step?: number;
}

/** Hatches a hill band across one period, knocking out everything below the ridge. */
function hill(b: Batch, period: number, top: (x: number) => number, o: HatchOpts) {
  const step = o.step ?? 3;
  const skipped = (x: number, y: number) => !!o.skip?.(x, y);
  // Knock out the land's body. A little past both ends so two copies meet without a hairline.
  const body: Pt[] = [];
  for (let x = -2; x <= period + 2; x += step) body.push([x, top(x)]);
  body.push([period + 2, VIEW_H + 4], [-2, VIEW_H + 4]);
  b.knock("land", body);

  // A second family of cuts crosses the contour rows along darker slopes.
  // Keep both ends on dry land, off the snow caps and inside the repeated tile.
  const grain = rng(period);
  for (let x = 11; x < period - 11; x += 1.4 + grain() * 2) {
    const slope = (top(x + 3) - top(x - 3)) / 6;
    const shade = o.light === 0 ? .6 : slope * o.light;
    if (shade < grain() * .28 - .08 || (o.snow && shade < .38)) continue;
    const y = top(x) + 2 + grain() * 23;
    const dx = (o.light || 1) * (3 + grain() * 7);
    const end = y + 6 + grain() * 11;
    if (end > o.floor || skipped(x, y) || skipped(x + dx, end) || (o.cap && y < o.cap(x))) continue;
    b.line("land", [[x, y], [x + dx * .6, (y + end) / 2], [x + dx, end]], .47, (o.opacity ?? .9) * .8);
  }
  const spread = o.spread ?? .87;
  for (let k = 0; k < 120; k++) {
    const offset = Math.pow(k, 1.22) * 1.7 * spread;
    let seg: Pt[] = [];
    let any = false;
    for (let x = 0; x <= period; x += step) {
      const raw = (top(x + step) - top(x - step)) / (2 * step);
      // Clamped, so a sharp peak does not send the rows straight down in a streak.
      const slope = Math.max(-0.6, Math.min(0.6, raw));
      const y = top(x) + offset * (1 + slope * 0.8) + (k ? .35 * Math.sin(x * .17 + k * 2) : 0);
      if (y < o.floor) any = true;
      const cut = 0.02 + (((k * 7919) % 13) / 13 - 0.5) * 0.09;
      const shaded = o.snow
        ? o.light === 0
          ? k % 4 === 0 || (slope > cut + 0.08 && k % 2 === 0)
          : slope * o.light > cut + 0.02 && k % 2 === 0
        : o.light === 0
          ? k % 2 === 0 || slope > cut - 0.02
          : slope * o.light > cut || k % 3 === 0;
      const ok = (k < 2 || grain() > .065) && y < o.floor && shaded && !skipped(x, y) && !(o.cap && y < o.cap(x));
      if (!ok) {
        b.line("land", seg, o.weight ?? 0.5, o.opacity ?? 0.9);
        seg = [];
      } else seg.push([x, y]);
    }
    b.line("land", seg, o.weight ?? 0.5, o.opacity ?? 0.9);
    if (!any) break;
  }
  let line: Pt[] = [];
  for (let x = 0; x <= period; x += step) {
    if (skipped(x, top(x) + 0.5)) {
      b.line("land", line, o.ridgeWeight ?? 1.1, o.opacity ?? 1);
      line = [];
    } else line.push([x, top(x)]);
  }
  b.line("land", line, o.ridgeWeight ?? 1.1, o.opacity ?? 1);
}

/** Spans of a horizontal line inside a polygon. */
function spansAt(poly: Pt[], y: number): [number, number][] {
  const xs: number[] = [];
  for (let i = 0; i < poly.length; i++) {
    const [x0, y0] = poly[i];
    const [x1, y1] = poly[(i + 1) % poly.length];
    if (y0 === y1 || y < Math.min(y0, y1) || y >= Math.max(y0, y1)) continue;
    xs.push(x0 + ((y - y0) / (y1 - y0)) * (x1 - x0));
  }
  xs.sort((a, c) => a - c);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < xs.length; i += 2) out.push([xs[i], xs[i + 1]]);
  return out;
}

/** Outlines a shape, clears what is behind it, and hatches its shaded side. */
function body(b: Batch, poly: Pt[], layer: Stroke["layer"] = "things", step = 2.1, from = 0.55, width = 0.5) {
  b.knock(layer, poly);
  const ys = poly.map((p) => p[1]);
  for (let y = Math.min(...ys) + step / 2; y < Math.max(...ys); y += step) {
    for (const [a, c] of spansAt(poly, y)) {
      const x0 = from >= 0 ? a + (c - a) * from : a;
      const x1 = from >= 0 ? c - 0.6 : a + (c - a) * -from;
      if (x1 - x0 > 1.5) b.line(layer, [[x0, y], [x1, y]], width, 0.9);
    }
  }
  b.line(layer, [...poly, poly[0]], 1);
}

/** The sky: sun or moon, rays, stars. It never moves. */
function canopy(time: TimeOfDay, season: Season) {
  const b = new Batch();
  // A canopy entering from the edge, clear of the sun and moon.
  const east = time === "dusk";
  for (let i = 0; i < 3; i++) {
    bough(b, east ? VIEW_W - 8 : 8, -4, 98 - i * 21,
      east ? Math.PI - .12 - i * .31 : .12 + i * .31, season, 332 + i);
  }
  return b.strokes();
}

function sky(time: TimeOfDay, r: () => number): { band: Band; focus: Pt } {
  const b = new Batch();
  const horizon = VIEW_H * 0.6;
  let focus: Pt;
  if (time === "night") {
    for (let i = 0; i < 130; i++) {
      const x = r() * VIEW_W;
      const y = r() * horizon * 0.95;
      b.dot("stars", x, y, 0.35 + r() * 0.85, [0.4, 0.6, 0.8, 0.95][Math.floor(r() * 4)]);
    }
    for (let i = 0; i < 9; i++) {
      const x = VIEW_W * (0.05 + r() * 0.9);
      const y = VIEW_H * (0.05 + r() * 0.32);
      const s = 2.5 + r() * 3;
      b.line("stars", [[x - s, y], [x + s, y]], 0.6);
      b.line("stars", [[x, y - s], [x, y + s]], 0.6);
    }
    const mr = VIEW_H * 0.095;
    const mx = VIEW_W * 0.7;
    const my = VIEW_H * 0.2;
    focus = [mx, my];
    b.knock("sun", Array.from({ length: 40 }, (_, i) => [mx + Math.cos((i / 40) * Math.PI * 2) * mr, my + Math.sin((i / 40) * Math.PI * 2) * mr] as Pt));
    b.arc("sun", mx, my, mr, Math.PI * 0.32, Math.PI * 1.68, 1.2);
    const off = mr * 0.5;
    for (let y = -mr + 1.5; y < mr; y += 2.1) {
      const hw = Math.sqrt(mr * mr - y * y);
      const right = Math.min(mx + hw, mx + off - hw);
      if (right > mx - hw + 1) b.line("sun", [[mx - hw, my + y], [right, my + y]], 0.6, 0.9);
    }
    // A faint halo of broken rings.
    for (const k of [1.5, 1.9]) {
      for (let a = 0; a < Math.PI * 2; a += 0.5) b.arc("rays", mx, my, mr * k, a, a + 0.28, 0.4, 0.45);
    }
  } else {
    const at: Record<Exclude<TimeOfDay, "night">, { x: number; y: number; s: number; rays: number; long: boolean }> = {
      dawn: { x: 0.68, y: horizon + 2, s: 1, rays: 218, long: true },
      day: { x: 0.62, y: VIEW_H * 0.24, s: 0.55, rays: 110, long: false },
      dusk: { x: 0.3, y: horizon - 6, s: 1.3, rays: 160, long: true },
    };
    const p = at[time];
    const sunR = VIEW_H * 0.14 * p.s;
    const sx = VIEW_W * p.x;
    const sy = p.y;
    focus = [sx, sy];
    const full = time === "day";
    const from = full ? 0 : 0.03;
    const span = full ? 2 : 0.94;
    for (let i = 0; i < p.rays; i++) {
      const a = Math.PI * (from + (span * i) / p.rays) + (r() - 0.5) * 0.012;
      const r0 = sunR * 1.3;
      const lift = p.long && Math.abs(a - Math.PI / 2) < 0.6 ? 1.1 : 0;
      const r1 = p.long ? sunR * (2 + r() * 1.7 + lift) : sunR * (1.6 + r() * 0.5 + (i % 2 ? 0 : 0.35));
      b.line("rays", [[sx + Math.cos(a) * r0, sy - Math.sin(a) * r0], [sx + Math.cos(a) * r1, sy - Math.sin(a) * r1]], i % 3 === 0 ? 0.7 : 0.5, 0.85);
    }
    b.arc("sun", sx, sy, sunR, full ? 0 : 0, full ? Math.PI * 2 : Math.PI, 1.3);
    for (let y = -sunR + 2; y < (full ? sunR : 0); y += 2.3) {
      const hw = Math.sqrt(sunR * sunR - y * y);
      b.line("sun", [[sx - hw, sy + y], [sx + hw, sy + y]], 0.6, 0.85);
    }
    if (time === "dusk") {
      // The first stars, on the side the sun has left.
      for (let i = 0; i < 28; i++) b.dot("stars", VIEW_W * (0.55 + r() * 0.43), VIEW_H * (0.04 + r() * 0.32), 0.45 + r() * 0.6, [0.4, 0.6, 0.8][Math.floor(r() * 3)]);
    }
  }
  // Broken sky hatching darkens toward the top of the plate.
  const cut = rng(381);
  for (let y = 3; y < 126; y += time === "dusk" ? 2.1 : 3.4) {
    for (let x = cut() * 38; x < VIEW_W - 82; x += 70 + cut() * 60) {
      const end = x + 25 + cut() * 56;
      if (Math.abs(x + 40 - focus[0]) < 116 || cut() < y / 154) continue;
      b.line("sky", [[x, y], [(end + x) / 2, y + cut()], [end, y - .5]], .42, time === "dusk" ? .58 : .28);
    }
  }
  return { band: { id: "sky", period: VIEW_W, depth: 0, strokes: b.strokes() }, focus };
}

function clouds(time: TimeOfDay, r: () => number): Band {
  const b = new Batch();
  const period = 2600;
  const list: [number, number, number][] = [
    [180, 0.32, 1],
    [620, 0.16, 0.65],
    [1050, 0.36, 0.85],
    [1500, 0.2, 0.75],
    [1950, 0.3, 1.05],
    [2350, 0.12, 0.55],
  ];
  for (const [x, v, s] of list) cloud(b, r, x, VIEW_H * v, VIEW_H * 0.08 * s * (time === "night" ? 0.9 : 1), true);
  return { id: "clouds", period, depth: 0.06, strokes: b.strokes() };
}

/** A folded sine with its fold rounded off: 1 at the peaks, 0 in the troughs. */
const peak = (a: number, p: number) => Math.pow(Math.max(0, 1.03 - Math.sqrt(Math.sin(a) ** 2 + 0.004)) / 1.03, p);

/** Far mountains: peaked, thin, pale, the way distance greys a print. */
function far(time: TimeOfDay, light: number, season: Season, r: () => number): Band {
  const b = new Batch();
  const period = 2400;
  const soft = ridge(period, VIEW_H * 0.55, VIEW_H * 0.05, [3, 7, 11], r);
  const phase = r() * 10;
  const phase2 = r() * 10;
  // Peaks: folded sines, two sizes, so the range reads as far mountains above the hills.
  const top = (x: number) =>
    soft(x) -
    VIEW_H * (0.09 + 0.07 * Math.sin((Math.PI * 2 * 3 * x) / period + phase2)) * peak((Math.PI * 4 * x) / period + phase, 2.6) -
    VIEW_H * 0.05 * peak((Math.PI * 11 * x) / period + phase2, 2);
  // Snow lies on the high peaks all year, and well down them in winter.
  const line = VIEW_H * (season === "winter" ? 0.5 : season === "summer" ? 0.41 : 0.44);
  const cap = (x: number) => line + Math.sin(x * 0.07) * 3 + Math.sin(x * 0.023 + 1) * 4;
  hill(b, period, top, { light: time === "night" ? 0 : light, floor: VIEW_H * 0.78, weight: 0.4, opacity: 0.55, ridgeWeight: 0.8, spread: 1.15, cap, snow: season === "winter" });
  // Short descending cuts describe the shaded faces below the snow line.
  for (let x = 12; x < period - 12; x += 2.3) {
    const slope = (top(x + 3) - top(x - 3)) / 6;
    const y = Math.max(top(x) + 1, cap(x));
    if (slope * light < .07 || y > top(x) + 24) continue;
    const h = 3 + r() * 15;
    b.line("land", [[x, y], [x + light * h * .26, y + h * .55], [x + light * h * .55, y + h]], .42, .55);
  }
  return { id: "far", period, depth: 0.18, strokes: b.strokes() };
}

/** Rolling hills with stippled clumps of trees. */
function mid(time: TimeOfDay, light: number, season: Season, r: () => number): Band {
  const b = new Batch();
  const period = 2800;
  const top = ridge(period, VIEW_H * 0.66, VIEW_H * 0.07, [2, 5, 9], r);
  hill(b, period, top, { light: time === "night" ? 0 : light, floor: VIEW_H * 0.92, weight: 0.45, opacity: 0.8, snow: season === "winter" });
  for (let n = 0; n < 16; n++) {
    const x0 = r() * period;
    const count = 4 + Math.floor(r() * 7);
    for (let t = 0; t < count; t++) {
      const tx = (x0 + t * 4.2 + r() * 2) % period;
      const tr = (1.6 + r() * 2) * (season === "winter" ? 0.7 : 1);
      b.dot("trees", tx, top(tx) - tr * 0.7, tr, season === "winter" ? 0.6 : 0.85);
    }
  }
  // Small hedgerows on the second ridge.
  for (let x = 45; x < period - 60; x += 82 + r() * 95) {
    for (let i = 0; i < 5; i++) {
      const tx = x + i * 9;
      roundTree(b, tx, top(tx) + 2, 3 + r() * 5, season, light, r);
    }
  }
  return { id: "mid", period, depth: 0.45, strokes: b.strokes() };
}

/**
 * A round-headed tree standing at (x, ground). Bare branches in winter, blossom in
 * spring, a full hatched crown in summer and autumn, with fruit when `fruit` is set.
 */
function roundTree(b: Batch, x: number, ground: number, tr: number, season: Season, light: number, r: () => number, fruit = false) {
  const ty = ground - 3 - tr * 0.8;
  if (season === "winter") {
    // Bare: a trunk that forks, and twigs reaching up and out.
    b.line("trees", [[x, ground], [x, ty + tr * 0.1]], 0.8);
    for (let k = 0; k < 5; k++) {
      const a = -Math.PI / 2 + (k - 2) * 0.42 + (r() - 0.5) * 0.2;
      const y0 = ty + tr * (0.6 - k * 0.05);
      const len = tr * (0.9 + r() * 0.4);
      const tip: Pt = [x + Math.cos(a) * len, y0 + Math.sin(a) * len];
      b.line("trees", [[x, y0], tip], 0.5, 0.9);
      b.line("trees", [tip, [tip[0] + Math.cos(a - 0.5) * len * 0.35, tip[1] + Math.sin(a - 0.5) * len * 0.35]], 0.4, 0.8);
      b.line("trees", [tip, [tip[0] + Math.cos(a + 0.5) * len * 0.3, tip[1] + Math.sin(a + 0.5) * len * 0.3]], 0.4, 0.8);
    }
    return;
  }
  b.knock("trees", Array.from({ length: 16 }, (_, i) => [x + Math.cos((i / 16) * Math.PI * 2) * tr, ty + Math.sin((i / 16) * Math.PI * 2) * tr] as Pt));
  // Broken masses of leaves follow the crown rather than a circular outline.
  const foliage = rng(Math.round(x * 19));
  for (let i = 0; i < 21; i++) {
    const a = i * Math.PI * 2 / 21;
    const d = tr * (.65 + foliage() * .35);
    const cx = x + Math.cos(a) * d, cy = ty + Math.sin(a) * d;
    const size = tr * (.08 + foliage() * .14);
    b.arc("trees", cx, cy, size, -a - 1, -a + 1, .55, .9);
    if (Math.cos(a) * light > -.2) b.dot("trees", cx, cy, size * .83, .82);
  }
  if (tr > 8) {
    for (let k = 0; k < 64; k++) {
      const a = foliage() * Math.PI * 2;
      const d = Math.sqrt(foliage()) * tr;
      const px = x + d * Math.cos(a), py = ty + d * Math.sin(a);
      b.line("trees", [[px - 2, py], [px, py - 1.6], [px + 1, py - .6]], .65, .85);
    }
  }
  const step = season === "spring" ? 2.6 : 1.9;
  for (let y = ty - tr + 2; y < ty + tr; y += step) {
    const hw = Math.sqrt(Math.max(0, tr * tr - (y - ty) ** 2));
    b.line("trees", [[x + hw * (light >= 0 ? -0.1 : -0.9), y], [x + hw * (light >= 0 ? 0.9 : 0.1), y]], 0.45, 0.85);
  }
  b.line("trees", [[x, ty + tr], [x, ground]], 0.8);
  if (season === "spring") {
    // Blossom: small open rings scattered over the crown.
    for (let k = 0; k < Math.round(tr * 1.4); k++) {
      const a = r() * Math.PI * 2;
      const d = Math.sqrt(r()) * tr * 0.85;
      b.arc("trees", x + Math.cos(a) * d, ty + Math.sin(a) * d, 0.8, 0, Math.PI * 2, 0.4, 0.9);
    }
  } else if (fruit) {
    // A few fruit on the shaded side of the crown, where they read against the hatching
    // as small open rounds; in autumn one or two have fallen.
    const n = season === "autumn" ? 4 : 2;
    const side = light >= 0 ? -1 : 1;
    for (let k = 0; k < n; k++) {
      const fx = x + side * tr * (0.15 + r() * 0.5);
      const fy = ty + (r() - 0.3) * tr * 1.1;
      b.knock("trees", Array.from({ length: 8 }, (_, i) => [fx + Math.cos((i / 8) * Math.PI * 2) * 1.3, fy + Math.sin((i / 8) * Math.PI * 2) * 1.3] as Pt));
      b.arc("trees", fx, fy, 1.1, 0, Math.PI * 2, 0.5, 0.95);
    }
    if (season === "autumn" && r() < 0.6) b.arc("trees", x + (r() - 0.5) * tr * 2, ground + 1.5, 1, 0, Math.PI * 2, 0.45, 0.85);
  }
}

/** An orchard: rows of fruit trees in step down the slope, nearer rows bigger. */
function orchard(b: Batch, at: number, top: (x: number) => number, season: Season, light: number, r: () => number) {
  for (let row = 0; row < 3; row++) {
    const gap = 24 + row * 8;
    const scale = 0.75 + row * 0.3;
    const drop = 4 + row * 15;
    for (let x = at - 150 + row * 9; x <= at + 150; x += gap) {
      roundTree(b, x, top(x) + drop, 4.5 * scale + r() * 1.2, season, light, r, true);
    }
  }
}

/** The river under its stone bridge, with the arch's reflection in the water. */
function riverAndBridge(
  b: Batch,
  at: number,
  rTop: number,
  rc: (y: number) => number,
  rw: (y: number) => number,
  rt: (y: number) => number,
  frozen: boolean,
  r: () => number,
) {
  // Banks.
  for (const side of [-1, 1]) {
    const pts: Pt[] = [];
    for (let y = rTop + 1; y <= VIEW_H; y += 3) pts.push([rc(y) + side * rw(y), y]);
    b.line("land", pts, 0.9);
  }
  // Ripples, or under ice a few long cracks.
  for (let y = rTop + 4; y < VIEW_H - 1; y += 2.2 + rt(y) * 4) {
    const t = rt(y);
    const x0 = rc(y) - rw(y) + 2;
    const x1 = rc(y) + rw(y) - 2;
    if (frozen) {
      if (r() < 0.18) b.line("water", [[x0 + (x1 - x0) * r() * 0.5, y], [x0 + (x1 - x0) * (0.5 + r() * 0.5), y + (r() - 0.5) * 2]], 0.4, 0.6);
      continue;
    }
    let x = x0 + r() * 8;
    while (x < x1) {
      const len = 3 + t * 18 + r() * 8;
      if (r() < 0.5) b.line("water", [[x, y], [Math.min(x1, x + len), y]], 0.45, 0.8);
      x += len + 4 + r() * 12;
    }
  }
  // The bridge: a stone span with one arch.
  const yb = rTop + 19;
  const c = rc(yb);
  const half = rw(yb) + 20;
  const archW = rw(yb) + 2;
  const foot = yb + 9;
  const ARCH_H = 13;
  const arch: Pt[] = [];
  for (let a = 0; a <= Math.PI + 0.001; a += Math.PI / 16) arch.push([c + Math.cos(a) * archW, foot - Math.sin(a) * ARCH_H]);
  const span: Pt[] = [[c - half, foot], [c - half - 3, yb - 9], [c + half + 3, yb - 9], [c + half, foot], ...arch];
  b.knock("things", span);
  // Courses of stone, then the joints between the stones, staggered.
  for (let y = yb - 6; y < foot; y += 3.2) {
    const pts = [[c - half, y], [c + half, y]] as Pt[];
    const inArch = (x: number) => Math.abs(x - c) < archW * Math.sqrt(Math.max(0, 1 - ((foot - y) / ARCH_H) ** 2));
    let seg: Pt[] = [];
    for (let x = pts[0][0]; x <= pts[1][0]; x += 2) {
      if (inArch(x)) {
        b.line("things", seg, 0.45, 0.85);
        seg = [];
      } else seg.push([x, y]);
    }
    b.line("things", seg, 0.45, 0.85);
    for (let x = c - half + ((y * 7) % 9); x < c + half; x += 9) {
      if (!inArch(x)) b.line("things", [[x, y], [x, y + 3.2]], 0.35, 0.7);
    }
  }
  b.line("things", [...span, span[0]], 1);
  b.line("things", [[c - half - 3, yb - 9], [c - half - 3, yb - 13], [c + half + 3, yb - 13], [c + half + 3, yb - 9]], 0.8);
  // The arch's reflection, broken by the water.
  // Mirrored, the arch closes into a ring: dark at its rim, broken by the ripples.
  if (!frozen) {
    for (let y = foot + 1.5; y < foot + ARCH_H * 0.8; y += 1.8) {
      const k = (y - foot) / ARCH_H;
      const hw = archW * Math.sqrt(Math.max(0, 1 - k * k));
      const wob = (r() - 0.5) * 2;
      b.line("water", [[c - hw - 3 + wob, y], [c - hw + 3 + wob, y]], 0.5, 0.75);
      b.line("water", [[c + hw - 3 - wob, y], [c + hw + 3 - wob, y]], 0.5, 0.75);
    }
  }
  void at;
}

/**
 * A wood of pines in three loose clumps, back to front: each pine is knocked out
 * whole before it is drawn, so a nearer tree cleanly covers the one behind it.
 */
function wood(b: Batch, at: number, top: (x: number) => number, snowy: boolean, light: number, r: () => number) {
  const pines: { x: number; base: number; h: number }[] = [];
  const clumps = [-105, 0, 110];
  for (const cx of clumps) {
    const n = 4 + Math.floor(r() * 3);
    for (let k = 0; k < n; k++) {
      const depth = r();
      let x = at + cx + (r() - 0.5) * 70;
      for (let tries = 0; tries < 8 && pines.some((p) => Math.abs(p.x - x) < 9); tries++) x = at + cx + (r() - 0.5) * 80;
      pines.push({ x, base: top(x) + 2 + depth * 16, h: 24 + depth * 22 + r() * 8 });
    }
  }
  pines.sort((p, q) => p.base - q.base);
  for (const p of pines) {
    const tiers = 4;
    const w = p.h * 0.34;
    const right: Pt[] = [];
    const left: Pt[] = [];
    for (let i = 0; i < tiers; i++) {
      const yTop = p.base - p.h + (p.h * 0.82 * i) / tiers;
      const yBot = p.base - p.h + (p.h * 0.82 * (i + 1)) / tiers + 2.5;
      const half = (w * (i + 1)) / tiers;
      right.push([p.x + half * 0.5, yTop + 2.5], [p.x + half, yBot]);
      left.push([p.x - half * 0.5, yTop + 2.5], [p.x - half, yBot]);
    }
    const poly: Pt[] = [[p.x, p.base - p.h], ...right, [p.x, right[right.length - 1][1]], ...left.reverse()];
    // Knock out the trunk too, so the hill's hatching doesn't run through it.
    b.knock("trees", [[p.x - 1.4, poly[tiers * 2][1]], [p.x + 1.4, poly[tiers * 2][1]], [p.x + 1.4, p.base + 2], [p.x - 1.4, p.base + 2]]);
    body(b, poly, "trees", snowy ? 3.6 : 2, light >= 0 ? 0.45 : -0.45, 0.45);
    b.line("trees", [[p.x, poly[tiers * 2][1]], [p.x, p.base + 2]], 0.9);
  }
}

/** The near hills, where the places are: windmill, fields, village, harbour, lighthouse, gate. */
function near(time: TimeOfDay, light: number, season: Season, r: () => number): { band: Band; actors: Actors } {
  const winter = season === "winter";
  const b = new Batch();
  const period = NEAR_PERIOD;
  const L = LANDMARKS;
  const hills = ridge(period, VIEW_H * 0.74, VIEW_H * 0.06, [4, 7, 12], r);
  const water = VIEW_H * 0.8;
  const lake: [number, number] = [L.harbor - 300, L.lighthouse - 60];
  // Flatten toward the water so the shore runs level; a headland rises for the lighthouse.
  const ease = (t: number) => t * t * (3 - 2 * t);
  const top = (x: number) => {
    const xx = ((x % period) + period) % period;
    let y = hills(xx);
    const into = Math.min(xx - (lake[0] - 140), lake[1] + 120 - xx);
    if (into > 0) y = y + (water + 1 - y) * ease(Math.min(1, into / 140));
    const head = Math.abs(xx - L.lighthouse);
    if (head < 110) y -= VIEW_H * 0.07 * ease(1 - head / 110);
    // A shallow valley for the river.
    const vale = Math.abs(xx - L.bridge);
    if (vale < 170) y += VIEW_H * 0.045 * ease(1 - vale / 170);
    return y;
  };
  // The river comes down the valley toward us, widening and bending, under the bridge.
  const rTop = top(L.bridge);
  const rt = (y: number) => Math.max(0, (y - rTop) / (VIEW_H - rTop));
  const rc = (y: number) => L.bridge + Math.sin(rt(y) * 3.4) * 34 * rt(y);
  const rw = (y: number) => 13 + rt(y) ** 1.3 * 34;
  const river = (x: number, y: number) => y > rTop - 0.5 && Math.abs(x - rc(y)) < rw(y);
  // The lake widens toward us, so its shores run in on a slant instead of dropping straight down.
  const left = (y: number) => lake[0] - (y - water) * 1.8;
  const right = (y: number) => lake[1] + (y - water) * 1.3;
  const wet = (x: number, y: number) => y >= water - 0.5 && x > left(y) && x < right(y);
  hill(b, period, top, { light: time === "night" ? 0 : light, floor: VIEW_H, skip: (x, y) => wet(x, y) || river(x, y), snow: winter });

  // The lake: level far shore, slanting near shores, and ripples longer toward us.
  b.line("land", [[left(water), water], [right(water), water]], 0.9);
  b.line("land", [[left(water), water], [left(VIEW_H), VIEW_H]], 0.9);
  b.line("land", [[right(water), water], [right(VIEW_H), VIEW_H]], 0.9);
  for (let y = water + 3; y < VIEW_H; y += 2 + ((y - water) / (VIEW_H - water)) * 4) {
    const t = (y - water) / (VIEW_H - water);
    let x = left(y) + 4 + r() * 20;
    while (x < right(y) - 4) {
      const len = 6 + t * 26 + r() * 18;
      if (r() < 0.45) b.line("water", [[x, y], [Math.min(right(y) - 3, x + len), y]], 0.45, 0.8);
      x += len + 6 + r() * 24;
    }
  }

  if (!winter) wavelets(b, time, water, lake[0], lake[1]);

  // A few mature trees break the skyline beside buildings, leaving their moving parts clear.
  for (const x of [L.windmill - 115, L.windmill + 97, L.village - 153, L.village + 135, L.gate - 158]) {
    const tree = rng(x);
    const h = 40 + tree() * 24;
    const y = top(x);
    b.solid("trees", [[x - 2, y + 3], [x + 1, y - h], [x + 2, y + 3]]);
    for (let i = -2; i <= 2; i++) {
      const tx = x + i * 12, ty = y - h + Math.abs(i) * 9;
      b.line("trees", [[x, y - h * .34], [tx, ty]], 1.5);
      roundTree(b, tx, ty + 12, 12 + tree() * 7, season, light, tree);
    }
  }

  // The windmill, its sails drawn on their own layer to turn.
  const mx = L.windmill;
  const mBase = top(mx) + 4;
  const mTop = mBase - VIEW_H * 0.24;
  body(b, [[mx - 15, mBase], [mx - 9, mTop + 12], [mx + 9, mTop + 12], [mx + 15, mBase]]);
  body(b, [[mx - 12, mTop + 12], [mx, mTop], [mx + 12, mTop + 12]], "things", 1.9, 0.45);
  b.line("things", [[mx - 3.5, mBase], [mx - 3.5, mBase - 12], [mx + 3.5, mBase - 12], [mx + 3.5, mBase]], 0.8);
  // Staggered masonry, two recessed windows and the cap's eaves.
  for (let row = 0; row < 14; row++) {
    const y = mTop + 14 + row * 4;
    const hw = 9 + row * .36;
    for (let x = mx - hw + 2 + row % 2 * 3; x < mx + hw - 1; x += 7) {
      b.line("things", [[x, y], [x, y + 2], [x + 2, y + 2]], .45, .8);
    }
  }
  for (const y of [mTop + 22, mTop + 39]) {
    b.solid("things", [[mx - 2, y], [mx, y - 2], [mx + 2, y], [mx + 2, y + 5], [mx - 2, y + 5]]);
  }
  b.line("things", [[mx - 12, mTop + 13], [mx + 12, mTop + 13]], 1.1);
  const hub: Pt = [mx, mTop + 5];
  b.dot("sails", hub[0], hub[1], 2.4);
  for (let k = 0; k < 4; k++) {
    const a = Math.PI / 4 + (k * Math.PI) / 2;
    const ux = Math.cos(a);
    const uy = Math.sin(a);
    const len = VIEW_H * 0.18;
    const tip: Pt = [hub[0] + ux * len, hub[1] + uy * len];
    const nx = -uy * 7.5;
    const ny = ux * 7.5;
    const s0: Pt = [hub[0] + ux * len * 0.22, hub[1] + uy * len * 0.22];
    const frame: Pt[] = [s0, tip, [tip[0] + nx, tip[1] + ny], [s0[0] + nx, s0[1] + ny]];
    b.knock("sails", frame);
    b.line("sails", [...frame.slice(1), s0], 0.8);
    for (let j = 1; j < 8; j++) {
      const t = 0.22 + (0.78 * j) / 8;
      const p: Pt = [hub[0] + ux * len * t, hub[1] + uy * len * t];
      b.line("sails", [p, [p[0] + nx, p[1] + ny]], 0.45, 0.9);
    }
    b.line("sails", [[s0[0] + nx / 2, s0[1] + ny / 2], [tip[0] + nx / 2, tip[1] + ny / 2]], .55);
    b.line("sails", [hub, tip], 1.1);
  }

  // Fields: furrows running down the slope, fanning toward us.
  const f0 = L.fields - 150;
  const f1 = L.fields + 150;
  for (let x = f0; x <= f1; x += 7) {
    const y0 = top(x) + 6;
    const lean = (x - L.fields) * 0.35;
    const pts: Pt[] = [];
    for (let t = 0; t <= 1.0001; t += 0.1) pts.push([x + lean * t, y0 + (VIEW_H - y0) * t]);
    b.knock("things", [[x - 1.6, y0], [x + 1.6, y0], [x + lean + 3, VIEW_H], [x + lean - 3, VIEW_H]]);
    if (winter) {
      // Under snow only every other furrow shows, broken where the drifts lie.
      if ((x - f0) % 14 === 0) for (let i = 0; i + 1 < pts.length; i += 2) b.line("things", [pts[i], pts[i + 1]], 0.5, 0.8);
    } else b.line("things", pts, (x - f0) % 14 === 0 ? 0.8 : 0.5, 0.9);
    if (season === "autumn" || season === "spring") {
      // Stubble after harvest, or the first shoots in spring: short ticks along the furrow.
      for (let t = 0.08; t < 1; t += 0.09) {
        const px = x + lean * t;
        const py = y0 + (VIEW_H - y0) * t;
        const h = 1.2 + t * 3;
        b.line("things", [[px, py], [px + (season === "spring" ? -0.6 : 0.4) * h, py - h]], 0.45, 0.85);
      }
    }
  }
  // Haystacks at the field's edge.
  for (const [hx, s] of [[L.fields + 175, 1], [L.fields + 205, 0.75]] as Pt[]) {
    const gy = top(hx) + 10;
    const pts: Pt[] = [];
    for (let a = 0; a <= Math.PI; a += 0.15) pts.push([hx + Math.cos(a) * 13 * s, gy - Math.sin(a) * 15 * s]);
    body(b, pts, "things", 1.8, winter ? 0.8 : 0.45);
  }

  // The village: cottages along the ridge, windows on a layer that lights at dusk.
  const chimneys: Pt[] = [];
  [-110, -60, -20, 30, 85].forEach((dx, i) => {
    const x = L.village + dx;
    const ground = top(x) + 6;
    const hw = 14 + (i % 2) * 5;
    const wallTop = ground - 17 - (i % 2) * 5;
    const rise = wallTop - 14 - (i % 2) * 3;
    body(b, [[x - hw, ground], [x - hw, wallTop], [x + hw, wallTop], [x + hw, ground]], "things", 2.1, 0.6);
    // Roofs are hatched, except under snow.
    body(b, [[x - hw - 4, wallTop + 1], [x, rise], [x + hw + 4, wallTop + 1]], "things", 1.7, winter ? 1 : 0);
    if (!winter) {
      for (let row = 1; row <= 4; row++) {
        const y = rise + (wallTop - rise) * row / 5;
        const w = (hw + 4) * row / 5;
        for (let u = x - w + 1; u < x + w; u += 4) {
          b.line("things", [[u, y], [u - .8, y + 2.4]], .5);
        }
      }
    }
    b.line("things", [[x + 2, ground], [x + 2, ground - 12], [x + 9, ground - 12], [x + 9, ground]], .85);
    b.dot("things", x + 4, ground - 5, .8);
    const wx = x - hw * 0.45;
    const wy = wallTop + 4;
    b.knock("things", [[wx - 3, wy], [wx + 3, wy], [wx + 3, wy + 5.5], [wx - 3, wy + 5.5]]);
    b.line("things", [[wx - 3, wy], [wx + 3, wy], [wx + 3, wy + 5.5], [wx - 3, wy + 5.5], [wx - 3, wy]], 0.7);
    b.line("things", [[wx, wy], [wx, wy + 5.5]], 0.4);
    for (let k = 0; k < 10; k++) {
      const a = (k / 10) * Math.PI * 2;
      b.line("glow", [[wx + Math.cos(a) * 6.5, wy + 2.7 + Math.sin(a) * 5.5], [wx + Math.cos(a) * 9.5, wy + 2.7 + Math.sin(a) * 8]], 0.45, 0.7);
    }
    const cx = x + hw * 0.5;
    b.knock("things", [[cx - 2, rise + 7], [cx - 2, rise - 2], [cx + 2, rise - 2], [cx + 2, rise + 9]]);
    b.line("things", [[cx - 2, rise + 7], [cx - 2, rise - 2], [cx + 2, rise - 2], [cx + 2, rise + 9]], 0.8);
    if (i !== 2) chimneys.push([cx, rise - 3]);
  });
  // A steeple behind the cottages.
  const sx = L.village + 5;
  const sg = top(sx) + 2;
  body(b, [[sx - 7, sg], [sx - 7, sg - 34], [sx + 7, sg - 34], [sx + 7, sg]], "things", 2, 0.5);
  body(b, [[sx - 8, sg - 33], [sx, sg - 62], [sx + 8, sg - 33]], "things", 1.8, 0.5);
  b.line("things", [[sx, sg - 62], [sx, sg - 70]], 0.8);
  b.line("things", [[sx - 3, sg - 67], [sx + 3, sg - 67]], 0.8);

  // The boat on the lake, drawn on its own layer to bob.
  const bx = L.harbor;
  const by = water + 16;
  body(b, [[bx - 30, by - 6], [bx + 32, by - 6], [bx + 23, by + 3], [bx - 23, by + 3]], "boat", 2, 0.5);
  b.line("boat", [[bx, by - 6], [bx, by - 72]], 1);
  const main: Pt[] = [[bx + 2, by - 69], [bx + 2, by - 9], [bx + 29, by - 9]];
  b.knock("boat", main);
  b.line("boat", [...main, main[0]], 0.85);
  for (let y = by - 64; y < by - 10; y += 3) {
    const t = (y - (by - 69)) / 60;
    b.line("boat", [[bx + 4, y], [bx + 2 + 27 * t - 2, y]], 0.4, 0.6);
  }
  const jib: Pt[] = [[bx - 2, by - 63], [bx - 2, by - 9], [bx - 26, by - 9]];
  b.knock("boat", jib);
  b.line("boat", [...jib, jib[0]], 0.85);
  for (let k = 0; k < 5; k++) {
    const y = by + 6 + k * 4;
    b.line("water", [[bx - 20 + Math.sin(k) * 3, y], [bx + 20 + Math.cos(k) * 3, y]], 0.5, 0.8 - k * 0.12);
  }

  // The lighthouse on its headland.
  const lx = L.lighthouse;
  const lg = top(lx) + 3;
  const lt = lg - VIEW_H * 0.2;
  body(b, [[lx - 10, lg], [lx - 6, lt], [lx + 6, lt], [lx + 10, lg]], "things", 2, 0.55);
  for (const t of [0.3, 0.62]) {
    const y = lg + (lt - lg) * t;
    const hw = 10 - 4 * t;
    b.line("things", [[lx - hw, y], [lx + hw, y]], 0.7);
  }
  b.line("things", [[lx - 9, lt], [lx + 9, lt]], 1);
  b.knock("things", [[lx - 5, lt], [lx - 5, lt - 9], [lx + 5, lt - 9], [lx + 5, lt]]);
  b.line("things", [[lx - 5, lt], [lx - 5, lt - 9], [lx + 5, lt - 9], [lx + 5, lt]], 0.8);
  b.line("things", [[lx - 7, lt - 9], [lx, lt - 15], [lx + 7, lt - 9]], 1);
  for (let j = -2; j <= 2; j++) {
    b.line("things", [[lx + 2.4 * j, lt], [lx + 2.4 * j, lt - 9]], .5);
    b.line("things", [[lx + 4 * j, lt], [lx + 4 * j, lt - 3]], .7);
  }
  b.line("things", [[lx - 9, lt - 3], [lx + 9, lt - 3]], .8);
  for (let y = lt + 9; y < lg - 5; y += 17) {
    b.solid("things", [[lx - 1, y], [lx + 2, y], [lx + 2, y + 5], [lx - 1, y + 5]]);
  }
  const lamp: Pt = [lx, lt - 4.5];

  // A fence along the ridge and a gate standing open.
  const g0 = L.gate - 130;
  const g1 = L.gate + 130;
  let prev: Pt | null = null;
  for (let x = g0; x <= g1; x += 26) {
    if (Math.abs(x - L.gate) < 14) {
      prev = null;
      continue;
    }
    const y = top(x) + 8;
    b.line("things", [[x, y], [x, y - 22]], 1.2);
    if (prev) {
      b.line("things", [[prev[0], prev[1] - 17], [x, y - 17]], 0.8);
      b.line("things", [[prev[0], prev[1] - 8], [x, y - 8]], 0.8);
    }
    prev = [x, y];
  }
  const gy = top(L.gate - 13) + 8;
  // The gate swung open toward us: its far end lower and nearer.
  const gate: Pt[] = [[L.gate - 13, gy - 20], [L.gate + 10, gy - 6], [L.gate + 10, gy + 8], [L.gate - 13, gy - 3]];
  b.knock("things", gate);
  b.line("things", [...gate, gate[0]], 1);
  b.line("things", [[L.gate - 13, gy - 20], [L.gate + 10, gy + 8]], 0.65);
  for (const t of [0.35, 0.7]) b.line("things", [[L.gate - 13, gy - 20 + 17 * t], [L.gate + 10, gy - 6 + 14 * t]], 0.65);
  // A path through the gap, widening toward us, cleared of hatching, with a rut down each side.
  const edge = (side: number) => {
    const pts: Pt[] = [];
    for (let t = 0; t <= 1.0001; t += 0.1) pts.push([L.gate + side * (4 + t * t * 70) + Math.sin(t * 3) * 12 * t, gy + 4 + (VIEW_H - gy - 4) * t]);
    return pts;
  };
  const [pl, pr] = [edge(-1), edge(1)];
  b.knock("things", [...pl, ...pr.slice().reverse()]);
  b.line("things", pl, 0.8);
  b.line("things", pr, 0.8);
  for (const k of [0.3, 0.7]) b.line("things", pl.map(([x], i): Pt => [x + (pr[i][0] - x) * k, pl[i][1]]).slice(3), 0.45, 0.7);

  orchard(b, L.orchard, top, season, light, r);
  riverAndBridge(b, L.bridge, rTop, rc, rw, rt, winter, r);
  wood(b, L.wood, top, winter, light, r);

  // Clumps of round trees, a little bigger than the mid band's.
  for (let n = 0; n < 14; n++) {
    const x0 = r() * period;
    if ([...Object.values(L)].some((v) => Math.abs(v - x0) < 170) || (x0 > lake[0] - 60 && x0 < lake[1] + 40)) continue;
    const count = 2 + Math.floor(r() * 4);
    for (let t = 0; t < count; t++) {
      const tx = x0 + t * 7 + r() * 3;
      roundTree(b, tx, top(tx) + 3, 3 + r() * 3, season, light, r);
    }
  }
  return { band: { id: "near", period, depth: 1, strokes: b.strokes() }, actors: { sailHub: hub, chimneys, boat: [bx, by], lamp } };
}

/** The foreground: a grassy bank along the bottom with tall seed heads. It moves fastest. */
function fore(season: Season, r: () => number): Band {
  const winter = season === "winter";
  const b = new Batch();
  const period = 1800;
  const top = ridge(period, VIEW_H * 0.955, VIEW_H * 0.025, [4, 9, 15], r);
  hill(b, period, top, { light: 1, floor: VIEW_H, weight: 0.55, ridgeWeight: 1.2, spread: 0.8, snow: winter });
  for (let x = 0; x < period; x += 5 + r() * 9) {
    const y = top(x);
    // In winter only a few stalks poke through the snow.
    if (winter && r() < 0.65) continue;
    const n = 2 + Math.floor(r() * 3);
    for (let k = 0; k < n; k++) {
      const hgt = 4 + r() * 8;
      const lean = (r() - 0.5) * 6;
      b.line("land", [[x + k * 1.5, y + 1], [x + k * 1.5 + lean * 0.4, y - hgt * 0.6], [x + k * 1.5 + lean, y - hgt]], 0.55, 0.9);
    }
  }
  // Now and then a clump of tall grass, the closest thing in the picture: long blades that arch over.
  for (let x = 80; x < period - 40; x += 160 + r() * 260) {
    const y = top(x) + 2;
    const n = 6 + Math.floor(r() * 5);
    for (let k = 0; k < n; k++) {
      const hgt = VIEW_H * (0.05 + r() * 0.08);
      const bend = (k - n / 2) * 2.2 + (r() - 0.5) * 6;
      const pts: Pt[] = [];
      for (let t = 0; t <= 1.0001; t += 0.125) pts.push([x + k * 1.2 + bend * t * t, y - hgt * Math.sin((t * Math.PI) / 2.2)]);
      b.line("land", pts, 0.6 + (k % 3 === 0 ? 0.25 : 0), 0.9);
    }
    if (r() < 0.6) {
      // A seed head nodding on a longer stem.
      const hgt = VIEW_H * (0.12 + r() * 0.05);
      const pts: Pt[] = [];
      for (let t = 0; t <= 1.0001; t += 0.1) pts.push([x + 4 + 10 * t * t, y - hgt * t + 6 * t * t]);
      b.line("land", pts, 0.6);
      const [hx, hy] = pts[pts.length - 1];
      for (let k = 0; k < 6; k++) b.dot("land", hx + 1.2 + k * 1.5, hy + 1 + k * 1.7, 1.15 - k * 0.1, 0.9);
    }
  }
  for (const x of [105, 390, 824, 990, 1410, 1670]) bank(b, x, top(x) + 6, season);
  return { id: "fore", period, depth: 1.6, strokes: b.strokes() };
}

/** Builds the whole land for a time of day. Same seed, same land. */
export function land(time: TimeOfDay, seed = 23, season: Season = "summer"): Land {
  // Dawn and day light from the right (the sun is right of centre), dusk from the left.
  const light = time === "dusk" ? 1 : -1;
  const s = sky(time, rng(seed));
  const n = near(time, light, season, rng(seed + 4));
  return {
    time,
    season,
    bands: [s.band, clouds(time, rng(seed + 1)), far(time, light, season, rng(seed + 2)), mid(time, light, season, rng(seed + 3)), n.band, fore(season, rng(seed + 5))],
    canopy: canopy(time, season),
    actors: n.actors,
    landmarks: LANDMARKS,
    focus: s.focus,
  };
}

/** The time of day for a clock hour. */
export function timeOfDay(hour: number): TimeOfDay {
  if (hour >= 5 && hour < 9) return "dawn";
  if (hour >= 9 && hour < 17) return "day";
  if (hour >= 17 && hour < 20) return "dusk";
  return "night";
}

/** The season for a date (northern hemisphere). */
export function seasonOf(d: Date): Season {
  const m = d.getMonth();
  return m === 11 || m < 2 ? "winter" : m < 5 ? "spring" : m < 8 ? "summer" : "autumn";
}

/**
 * The day's weather: seeded by the date, weighted by the season, the same all day.
 * No location and no network: it's the plate's weather, not a forecast.
 */
export function weatherFor(d: Date, season = seasonOf(d)): Weather {
  const r = rng(d.getFullYear() * 400 + d.getMonth() * 32 + d.getDate());
  for (let i = 0; i < 3; i++) r();
  const roll = r();
  const odds: Record<Season, [Weather, number][]> = {
    winter: [["snow", 0.22], ["mist", 0.12]],
    spring: [["rain", 0.18], ["mist", 0.12]],
    summer: [["rain", 0.08], ["mist", 0.05]],
    autumn: [["mist", 0.2], ["rain", 0.15]],
  };
  let acc = 0;
  for (const [w, p] of odds[season]) {
    acc += p;
    if (roll < acc) return w;
  }
  return "clear";
}

/** Camera position (near-band units) that centres a landmark. */
export function cameraFor(landmark: Landmark): number {
  return LANDMARKS[landmark] - VIEW_W / 2;
}

/** A band's offset into its own period for a camera position: always in [0, period). */
export function bandOffset(band: Pick<Band, "period" | "depth">, camera: number): number {
  const o = (camera * band.depth) % band.period;
  return o < 0 ? o + band.period : o;
}
