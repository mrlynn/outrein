/**
 * Procedural engravings: landscapes drawn as hatched line art, like plates in an
 * old field guide. Everything is drawn in `currentColor`, so a plate takes the
 * theme's --oh-engrave ink and flips with light and dark.
 *
 * Lines are batched into a handful of <path>s by stroke weight, so a plate with
 * thousands of hatch strokes is still only a few DOM nodes.
 */

/** `dreaming` is the night land under a sky full of slow cloud banks. */
export type Scene = "dawn" | "night" | "dreaming";

export interface Stroke {
  /** Path data for many strokes at once. */
  d: string;
  width: number;
  opacity: number;
  /** Filled shapes (stipple, stars, foliage) rather than lines. */
  fill?: boolean;
  /** Filled with the paper colour, to clear lines behind a shape drawn on top. */
  knock?: boolean;
  /** Which layer it belongs to, so CSS can animate rays apart from the land. */
  layer: "sky" | "stars" | "sun" | "rays" | "cloud" | "land" | "trees" | "glow" | "things" | "sails" | "water" | "boat" | "mist";
}

export interface Plate {
  width: number;
  height: number;
  /** The sun or moon centre, for animating from it. */
  focus: { x: number; y: number };
  strokes: Stroke[];
  /** Where windmill sails turn about, when the plate has some. */
  sailHub?: { x: number; y: number };
}

/** A small seeded generator, so a plate looks the same on every launch. */
export function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

export const f = (n: number) => (Math.round(n * 10) / 10).toString();

export class Batch {
  private parts = new Map<string, { s: Stroke; d: string[] }>();
  line(layer: Stroke["layer"], pts: [number, number][], width: number, opacity = 1) {
    if (pts.length < 2) return;
    this.get(layer, width, opacity, false).push(`M${pts.map(([x, y]) => `${f(x)} ${f(y)}`).join("L")}`);
  }
  dot(layer: Stroke["layer"], x: number, y: number, r: number, opacity = 1) {
    // A circle as two arcs, so many dots share one path.
    this.get(layer, 0, opacity, true).push(
      `M${f(x - r)} ${f(y)}a${f(r)} ${f(r)} 0 1 0 ${f(2 * r)} 0a${f(r)} ${f(r)} 0 1 0 ${f(-2 * r)} 0`,
    );
  }
  arc(layer: Stroke["layer"], cx: number, cy: number, r: number, from: number, to: number, width: number, opacity = 1) {
    const steps = Math.max(4, Math.ceil(((to - from) * r) / 4));
    const pts: [number, number][] = [];
    for (let i = 0; i <= steps; i++) {
      const a = from + ((to - from) * i) / steps;
      pts.push([cx + Math.cos(a) * r, cy - Math.sin(a) * r]);
    }
    this.line(layer, pts, width, opacity);
  }
  /** A closed shape filled with the paper colour, hiding what was drawn before it. */
  knock(layer: Stroke["layer"], pts: [number, number][]) {
    if (pts.length < 3) return;
    this.get(layer, 0, 1, false, true).push(`M${pts.map(([x, y]) => `${f(x)} ${f(y)}`).join("L")}Z`);
  }
  /** A closed, ink-filled shape. */
  solid(layer: Stroke["layer"], pts: [number, number][], opacity = 1) {
    if (pts.length < 3) return;
    this.get(layer, 0, opacity, true).push(`M${pts.map(([x, y]) => `${f(x)} ${f(y)}`).join("L")}Z`);
  }
  private get(layer: Stroke["layer"], width: number, opacity: number, fill: boolean, knock = false) {
    const key = `${layer}|${width}|${opacity}|${fill}|${knock}`;
    let entry = this.parts.get(key);
    if (!entry) {
      entry = { s: { d: "", width, opacity, fill, layer, ...(knock ? { knock } : {}) }, d: [] };
      this.parts.set(key, entry);
    }
    return entry.d;
  }
  strokes(): Stroke[] {
    return [...this.parts.values()].map(({ s, d }) => ({ ...s, d: d.join("") }));
  }
}

/** Merges overlapping [a, b] intervals. */
export function union(spans: [number, number][]): [number, number][] {
  const sorted = spans.filter(([a, b]) => b > a).sort((p, q) => p[0] - q[0]);
  const out: [number, number][] = [];
  for (const s of sorted) {
    const last = out[out.length - 1];
    if (last && s[0] <= last[1]) last[1] = Math.max(last[1], s[1]);
    else out.push([s[0], s[1]]);
  }
  return out;
}

/** A cumulus cloud: scalloped top edge, hatched underside. */
export function cloud(b: Batch, r: () => number, cx: number, cy: number, scale: number, solid = false) {
  const bumps: { x: number; y: number; r: number }[] = [];
  const n = 4 + Math.floor(r() * 3);
  for (let i = 0; i < n; i++) {
    const t = i / (n - 1) - 0.5;
    const rad = scale * (0.55 + (1 - Math.abs(t) * 1.6) * 0.55 + r() * 0.15);
    bumps.push({ x: cx + t * scale * 4.2, y: cy - rad * 0.35, r: rad });
  }
  const base = cy + scale * 0.35;
  if (solid) {
    // A cloud is in front of the sun and the stars: clear its body to paper before drawing it.
    const x0 = Math.min(...bumps.map((p) => p.x - p.r));
    const x1 = Math.max(...bumps.map((p) => p.x + p.r));
    const top: [number, number][] = [];
    for (let x = x0; x <= x1 + 0.01; x += 1.5) {
      let y = base;
      for (const p of bumps) {
        const dx = x - p.x;
        if (Math.abs(dx) < p.r) y = Math.min(y, p.y - Math.sqrt(p.r * p.r - dx * dx));
      }
      top.push([x, Math.min(y, base)]);
    }
    b.knock("cloud", [...top, [x1, base + 1.5], [x0, base + 1.5]]);
  }
  if (solid) {
    // Curved inner hatch marks describe the folds beneath the sunlit cloud tops.
    for (const { x, y, r: radius } of bumps) {
      for (let i = 1; i <= 5; i++) {
        b.arc("cloud", x, y, radius * (1 - i * .105), .25 + i * .13, 1.85 + i * .15, .43, .62);
      }
    }
  }
  // Outline: the upper arc of each bump that is not inside a neighbour.
  for (const p of bumps) {
    const seg: [number, number][] = [];
    for (let a = 0.05; a <= Math.PI - 0.05; a += 0.08) {
      const x = p.x + Math.cos(a) * p.r;
      const y = p.y - Math.sin(a) * p.r;
      const inside = bumps.some((q) => q !== p && Math.hypot(x - q.x, y - q.y) < q.r - 0.5);
      if (inside || y > base) {
        if (seg.length > 1) b.line("cloud", seg, 0.8);
        seg.length = 0;
      } else seg.push([x, y]);
    }
    if (seg.length > 1) b.line("cloud", seg, 0.8);
  }
  // Hatching: horizontal strokes across the cloud body, denser toward the shaded base.
  const top = Math.min(...bumps.map((p) => p.y - p.r));
  for (let y = top + 3; y < base; y += 2.4) {
    const shade = (y - top) / (base - top);
    if (r() > 0.25 + shade * 0.75) continue;
    const spans = union(
      bumps.map((p) => {
        const dy = y - p.y;
        if (Math.abs(dy) >= p.r) return [0, 0] as [number, number];
        const hw = Math.sqrt(p.r * p.r - dy * dy);
        return [p.x - hw + 2, p.x + hw - 2] as [number, number];
      }),
    );
    for (const [a, c] of spans) {
      // Break each line once or twice, the way a burin skips.
      let x = a;
      while (x < c) {
        const len = (c - a) * (0.25 + r() * 0.5);
        const end = Math.min(c, x + len);
        if (r() > 0.15) b.line("cloud", [[x, y], [end, y]], 0.55, 0.9);
        x = end + 2 + r() * 4;
      }
    }
  }
  // A few loose wisps trailing off the ends.
  for (let k = 0; k < 3; k++) {
    const y = base - k * 2.6;
    const side = k % 2 ? 1 : -1;
    const x0 = cx + side * scale * (2.3 + r() * 0.4);
    b.line("cloud", [[x0, y], [x0 + side * scale * (0.8 + r() * 1.2), y]], 0.5, 0.75);
  }
}

/**
 * Draws a plate. `dawn` is a sunrise over rolling hills with trees on the ridges;
 * `night` is the same land under a crescent moon and stars.
 */
/** What a scene may add on top of the land: the sky line and helpers to stay clear of it. */
export interface Ground {
  w: number;
  h: number;
  horizon: number;
  /** The top of the land at x. */
  skyline: (x: number) => number;
  r: () => number;
}

export interface EngraveOptions {
  scene?: Scene;
  width?: number;
  height?: number;
  seed?: number;
  /** Where the sun sits, as a share of the width. */
  sunX?: number;
  /** Sun size against the default. */
  sunScale?: number;
  /** `short` is a low, late sun with a tight fan. */
  rays?: "long" | "short" | "none";
  /** Clouds as [x share, y share, scale]. Leave out for the scene's own. */
  clouds?: [number, number, number][];
  /** Early stars in a day sky, kept to the side away from the sun. */
  dayStars?: number;
  /** Draws things on the land after it is engraved, such as a windmill. */
  decorate?: (b: Batch, g: Ground) => { sailHub?: { x: number; y: number } } | void;
}

export function engrave({
  scene = "dawn",
  width: w = 1000,
  height: h = 300,
  seed = 11,
  sunX = 0.5,
  sunScale = 1,
  rays = "long",
  clouds: cloudList,
  dayStars = 0,
  decorate,
}: EngraveOptions = {}): Plate {
  const r = rng(seed);
  const b = new Batch();
  const night = scene !== "dawn";
  const dreaming = scene === "dreaming";
  const cx = w * 0.5;
  const sx = w * sunX;
  const horizon = h * 0.64;
  const sunR = h * 0.15 * sunScale;

  // The hills come first, so the sky can stop where the land begins.
  const hills: ((x: number) => number)[] = [];
  for (let i = 0; i < 4; i++) {
    const base = horizon + i * h * 0.075;
    const amp = h * (0.07 + r() * 0.06);
    const p1 = r() * 6;
    const p2 = r() * 6;
    const f1 = 0.8 + r() * 0.9;
    hills.push((x) => {
      const u = x / w;
      return base - amp * (Math.sin(u * Math.PI * 2 * f1 + p1) * 0.7 + Math.sin(u * Math.PI * 5.3 + p2) * 0.3) - amp * 0.8 * Math.sin(u * Math.PI);
    });
  }
  const skyline = (x: number) => Math.min(...hills.map((g) => g(x)));
  // The land tapers to a point at each end, like a vignette on a plate.
  const taper = (x: number) => 1 - Math.pow(Math.abs((x / w - 0.5) * 2), 3);
  const bottom = h * 0.99;
  const edge = (x: number) => bottom - (1 - taper(x)) * h * 0.45;

  // Draws a line sampled along its length, leaving out what the land hides.
  const skyLine = (layer: Stroke["layer"], x0: number, y0: number, x1: number, y1: number, width: number, opacity = 1) => {
    const n = Math.max(2, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / 2));
    let seg: [number, number][] = [];
    for (let i = 0; i <= n; i++) {
      const x = x0 + ((x1 - x0) * i) / n;
      const y = y0 + ((y1 - y0) * i) / n;
      if (y > skyline(x) - 0.8) {
        b.line(layer, seg, width, opacity);
        seg = [];
      } else seg.push([x, y]);
    }
    b.line(layer, seg, width, opacity);
  };

  // Clouds, kept clear of the sun and moon.
  const clouds: [number, number, number][] = cloudList ?? (dreaming
    ? [
        [0.14, 0.4, 1.1],
        [0.86, 0.38, 1.15],
        [0.3, 0.2, 0.8],
        [0.7, 0.16, 0.85],
        [0.63, 0.47, 0.5],
        [0.06, 0.12, 0.55],
        [0.95, 0.1, 0.6],
      ]
    : [
        [0.2, 0.36, 1],
        [0.8, 0.33, 1.05],
        [0.33, 0.17, 0.65],
        [0.68, 0.2, 0.75],
      ]);
  // Stars keep out of the clouds.
  const inCloud = (x: number, y: number) =>
    clouds.some(([u, v, sc]) => Math.abs(x - w * u) < h * 0.085 * sc * 3.2 && Math.abs(y - h * v) < h * 0.085 * sc * 2.2);

  let focus = { x: sx, y: horizon };
  if (!night) {
    // Rays: a fan from the sun, longer near the zenith, stopped by the land.
    const n = rays === "none" ? 0 : rays === "short" ? 90 : 150;
    for (let i = 0; i < n; i++) {
      const a = Math.PI * (0.03 + (0.94 * i) / (n - 1)) + (r() - 0.5) * 0.012;
      const r0 = sunR * 1.25;
      const lift = rays === "long" && Math.abs(a - Math.PI / 2) < 0.6 ? 1.1 : 0;
      const r1 = rays === "long" ? sunR * (2 + r() * 1.7 + lift) : sunR * (1.6 + r() * 0.5 + (i % 2 ? 0 : 0.3));
      const pts: [number, number][] = [];
      for (let t = r0; t <= r1; t += 4) {
        const x = sx + Math.cos(a) * t;
        const y = horizon - Math.sin(a) * t;
        if (y > skyline(x) - 2) break;
        pts.push([x, y]);
      }
      b.line("rays", pts, i % 3 === 0 ? 0.7 : 0.5, 0.85);
    }
    // The sun: an outlined half disc, hatched across.
    let rim: [number, number][] = [];
    for (let a = 0; a <= Math.PI + 0.001; a += 0.04) {
      const x = sx + Math.cos(a) * sunR;
      const y = horizon - Math.sin(a) * sunR;
      if (y > skyline(x) - 0.8) {
        b.line("sun", rim, 1.3);
        rim = [];
      } else rim.push([x, y]);
    }
    b.line("sun", rim, 1.3);
    for (let y = -sunR + 2; y < 0; y += 2.3) {
      const hw = Math.sqrt(sunR * sunR - y * y);
      skyLine("sun", sx - hw, horizon + y, sx + hw, horizon + y, 0.6, 0.85);
    }
  } else {
    // Stars: stippled dots and a few four-point sparkles.
    // (Day skies can ask for a few early ones too; see dayStars below.)
    for (let i = 0; i < 90; i++) {
      const x = r() * w;
      const y = r() * horizon * 0.85;
      if (y > skyline(x) - 6 || inCloud(x, y)) continue;
      // Four brightnesses, so the stars batch into a few paths that can twinkle apart.
      b.dot("stars", x, y, 0.4 + r() * 0.8, [0.4, 0.6, 0.8, 0.95][Math.floor(r() * 4)]);
    }
    for (let i = 0; i < 7; i++) {
      const x = w * (0.1 + r() * 0.8);
      const y = h * (0.06 + r() * 0.3);
      const s = 3 + r() * 3;
      if (inCloud(x, y)) continue;
      b.line("stars", [[x - s, y], [x + s, y]], 0.6);
      b.line("stars", [[x, y - s], [x, y + s]], 0.6);
    }
    // A crescent moon, hatched, high and to the right.
    const mr = sunR * 0.8;
    const mx = cx + w * 0.02;
    const my = horizon - sunR * 2.5;
    const off = mr * 0.5;
    focus = { x: mx, y: my };
    b.arc("sun", mx, my, mr, Math.PI * 0.32, Math.PI * 1.68, 1.2);
    for (let y = -mr + 1.5; y < mr; y += 2.1) {
      const hw = Math.sqrt(mr * mr - y * y);
      const inner = mr * mr - y * y > 0 ? Math.sqrt(Math.max(0, mr * mr - y * y)) : 0;
      // The lit part runs from the left edge to the shadow disc's left edge.
      const right = Math.min(mx + hw, mx + off - inner);
      if (right > mx - hw + 1) b.line("sun", [[mx - hw, my + y], [right, my + y]], 0.6, 0.9);
    }
  }

  if (!night && dayStars > 0) {
    // Early stars on the side of the sky the sun has left.
    const away = sx > cx ? [0.03, 0.45] : [0.55, 0.97];
    for (let i = 0; i < dayStars; i++) {
      const x = w * (away[0] + r() * (away[1] - away[0]));
      const y = h * (0.04 + r() * 0.3);
      if (inCloud(x, y)) continue;
      b.dot("stars", x, y, 0.5 + r() * 0.7, [0.4, 0.6, 0.8][Math.floor(r() * 3)]);
    }
  }

  for (const [u, v, s] of clouds) cloud(b, r, w * u, h * v, h * 0.085 * s);

  // Hills, back to front: hatch rows follow each ridge down until a nearer hill hides them.
  hills.forEach((hf, i) => {
    const front = hills.slice(i + 1);
    const hidden = (x: number, y: number) => front.some((g) => g(x) < y - 0.3);
    for (let k = 0; k < 80; k++) {
      const offset = Math.pow(k, 1.22) * 1.7;
      let seg: [number, number][] = [];
      for (let x = 0; x <= w; x += 3) {
        const slope = (hf(x + 3) - hf(x - 3)) / 6;
        const y = hf(x) + offset * (1 + slope * 0.8);
        // Slopes facing the light get sparse hatching; slopes facing away are dense.
        // Each row switches at a slightly different slope, so light and shade meet raggedly.
        const cut = 0.02 + (((k * 7919) % 13) / 13 - 0.5) * 0.09;
        const shaded = night ? k % 2 === 0 || slope > cut - 0.02 : slope > cut || k % 3 === 0;
        const ok = y < edge(x) && !hidden(x, y) && shaded && y > hf(x) - 0.1;
        if (!ok) {
          b.line("land", seg, 0.5, 0.9);
          seg = [];
        } else seg.push([x, y]);
      }
      b.line("land", seg, 0.5, 0.9);
    }
    // The ridge line itself, a heavier cut.
    let ridge: [number, number][] = [];
    for (let x = 0; x <= w; x += 3) {
      const y = hf(x);
      if (hidden(x, y) || y > edge(x)) {
        b.line("land", ridge, 1.1);
        ridge = [];
      } else ridge.push([x, y]);
    }
    b.line("land", ridge, 1.1);
    // Clumps of trees along the nearer ridges, stippled.
    if (i >= 1) {
      for (let n = 0; n < 7; n++) {
        const x0 = w * (0.12 + r() * 0.76);
        if (taper(x0) < 0.4) continue;
        const count = 4 + Math.floor(r() * 7);
        for (let t = 0; t < count; t++) {
          const tx = x0 + t * 4.2 + r() * 2;
          const ty = hf(tx);
          const tr = 1.8 + r() * 2.2;
          if (hidden(tx, ty)) continue;
          b.dot("trees", tx, ty - tr * 0.7, tr, 0.92);
        }
      }
    }
  });

  const extra = decorate?.(b, { w, h, horizon, skyline, r }) || {};
  return { width: w, height: h, focus, strokes: b.strokes(), ...extra };
}
