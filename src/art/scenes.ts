/**
 * Story plates: the landscape plates with something on the land that says what
 * the greeting says. A windmill turning while threads work, cottages lighting
 * up at dusk, a field in rows for a garden project, a boat on a weekend, a
 * window and a candle late at night, a gate standing open for a return.
 */
import { Batch, cloud, engrave, rng, type Ground, type Plate } from "./engrave";

export type Story = "fields" | "windmill" | "dusk" | "window" | "harbor" | "gate";

type Pt = [number, number];

/** Spans of a horizontal line inside a convex-ish polygon. */
function spansAt(poly: Pt[], y: number): [number, number][] {
  const xs: number[] = [];
  for (let i = 0; i < poly.length; i++) {
    const [x0, y0] = poly[i];
    const [x1, y1] = poly[(i + 1) % poly.length];
    if (y0 === y1 || y < Math.min(y0, y1) || y >= Math.max(y0, y1)) continue;
    xs.push(x0 + ((y - y0) / (y1 - y0)) * (x1 - x0));
  }
  xs.sort((a, b) => a - b);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < xs.length; i += 2) out.push([xs[i], xs[i + 1]]);
  return out;
}

/** Outlines a shape, clears what is behind it, and hatches it from `from` (share of its width) to the right. */
function body(b: Batch, poly: Pt[], step = 2.2, from = 0.55, width = 0.5) {
  b.knock("things", poly);
  const ys = poly.map((p) => p[1]);
  for (let y = Math.min(...ys) + step / 2; y < Math.max(...ys); y += step) {
    for (const [a, c] of spansAt(poly, y)) {
      const x0 = a + (c - a) * from;
      if (c - x0 > 1.5) b.line("things", [[x0, y], [c - 0.6, y]], width, 0.9);
    }
  }
  b.line("things", [...poly, poly[0]], 1);
}

/** A field in rows running off toward the sun, with seedlings coming up. */
function fields(b: Batch, g: Ground) {
  const { w, h } = g;
  const top = h * 0.78;
  const vx = w * 0.5;
  const vy = h * 0.6;
  const field: Pt[] = [
    [w * 0.2, top],
    [w * 0.8, top],
    [w * 0.98, h],
    [w * 0.02, h],
  ];
  b.knock("things", field);
  b.line("things", [field[0], field[1]], 0.9);
  for (let i = -14; i <= 14; i++) {
    const bx = vx + i * w * 0.036;
    const t0 = (top - vy) / (h - vy);
    const p0: Pt = [vx + (bx - vx) * t0, top];
    b.line("things", [p0, [bx, h]], i % 2 ? 0.5 : 0.8, 0.9);
    if (i % 2 === 0) {
      // Seedlings along the ridge of every other row, bigger as they come near.
      for (let k = 1; k < 7; k++) {
        const t = t0 + (1 - t0) * (k / 7) ** 1.3;
        const x = vx + (bx - vx) * t;
        const y = vy + (h - vy) * t;
        if (y > h - 3) continue;
        const s = 1.2 + t * 3.4;
        b.line("trees", [[x - s, y - s * 0.9], [x, y], [x + s, y - s * 0.9]], 0.55 + t * 0.3);
        b.line("trees", [[x, y], [x, y - s * 1.1]], 0.5);
      }
    }
  }
  // A watering can resting at the field's edge.
  const cx = w * 0.84;
  const cy = h * 0.9;
  body(b, [[cx - 12, cy - 16], [cx + 10, cy - 16], [cx + 12, cy], [cx - 14, cy]], 2, 0.5);
  b.line("things", [[cx + 11, cy - 10], [cx + 28, cy - 22], [cx + 31, cy - 20]], 1);
  b.arc("things", cx - 1, cy - 16, 9, 0.2, Math.PI - 0.2, 0.9);
}

/** A post mill on the ridge, its sails on their own layer so they can turn. */
function windmill(b: Batch, g: Ground) {
  const { w, h, skyline } = g;
  const x = w * 0.27;
  const base = skyline(x) + 4;
  const top = base - h * 0.32;
  body(b, [[x - 18, base], [x - 11, top + 14], [x + 11, top + 14], [x + 18, base]], 2.1, 0.5);
  body(b, [[x - 14, top + 14], [x, top], [x + 14, top + 14]], 1.9, 0.45);
  b.line("things", [[x - 4, base], [x - 4, base - 14], [x + 4, base - 14], [x + 4, base]], 0.8);
  const hub: Pt = [x, top + 6];
  b.dot("sails", hub[0], hub[1], 2.6);
  for (let k = 0; k < 4; k++) {
    const a = Math.PI / 4 + (k * Math.PI) / 2;
    const ux = Math.cos(a);
    const uy = Math.sin(a);
    const L = h * 0.24;
    const tip: Pt = [hub[0] + ux * L, hub[1] + uy * L];
    b.line("sails", [hub, tip], 1.1);
    // The lattice sail sits on one side of the stock.
    const nx = -uy * 9;
    const ny = ux * 9;
    const s0: Pt = [hub[0] + ux * L * 0.22, hub[1] + uy * L * 0.22];
    const frame: Pt[] = [s0, tip, [tip[0] + nx, tip[1] + ny], [s0[0] + nx, s0[1] + ny]];
    b.knock("sails", frame);
    b.line("sails", [...frame.slice(1), s0], 0.8);
    for (let j = 1; j < 9; j++) {
      const t = 0.22 + (0.78 * j) / 9;
      const p: Pt = [hub[0] + ux * L * t, hub[1] + uy * L * t];
      b.line("sails", [p, [p[0] + nx, p[1] + ny]], 0.45, 0.9);
    }
    b.line("sails", [hub, tip], 1.1);
  }
  return { sailHub: { x: hub[0], y: hub[1] } };
}

/** Cottages along the ridge with their windows lit, and smoke going straight up. */
function dusk(b: Batch, g: Ground) {
  const { w, skyline, r } = g;
  const houses = [0.17, 0.25, 0.31, 0.4];
  houses.forEach((u, i) => {
    const x = w * u;
    const ground = skyline(x) + 5;
    const hw = 13 + (i % 2) * 5;
    const wallTop = ground - 15 - (i % 2) * 4;
    const ridge = wallTop - 13 - (i % 2) * 3;
    body(b, [[x - hw, ground], [x - hw, wallTop], [x + hw, wallTop], [x + hw, ground]], 2.1, 0.6);
    body(b, [[x - hw - 4, wallTop + 1], [x, ridge], [x + hw + 4, wallTop + 1]], 1.7, 0);
    // A lit window: an empty pane with a soft glow of short strokes.
    const wx = x - hw * 0.45;
    const wy = wallTop + 4;
    b.knock("glow", [[wx - 3.5, wy], [wx + 3.5, wy], [wx + 3.5, wy + 6], [wx - 3.5, wy + 6]]);
    b.line("glow", [[wx - 3.5, wy], [wx + 3.5, wy], [wx + 3.5, wy + 6], [wx - 3.5, wy + 6], [wx - 3.5, wy]], 0.7);
    for (let k = 0; k < 10; k++) {
      const a = (k / 10) * Math.PI * 2;
      b.line("glow", [[wx + Math.cos(a) * 7, wy + 3 + Math.sin(a) * 6], [wx + Math.cos(a) * 10, wy + 3 + Math.sin(a) * 8.5]], 0.45, 0.7);
    }
    // Chimney smoke.
    const cx = x + hw * 0.5;
    b.line("things", [[cx - 2, ridge + 6], [cx - 2, ridge - 2], [cx + 2, ridge - 2], [cx + 2, ridge + 8]], 0.8);
    const pts: Pt[] = [];
    for (let k = 0; k < 18; k++) pts.push([cx + Math.sin(k * 0.7 + i) * (1 + k * 0.25), ridge - 4 - k * 2.6]);
    b.line("cloud", pts, 0.55, 0.7);
  });
  void r;
}

/** Spot plates for the window scene: the night through an arched window, a candle on the sill. */
function windowScene(seed: number): Plate {
  const w = 1000;
  const h = 300;
  const night = engrave({ scene: "night", seed, clouds: [[0.42, 0.4, 0.7], [0.6, 0.18, 0.55]] });
  const b = new Batch();
  const r = rng(seed);
  const L = 360;
  const R = 640;
  const top = 26;
  const sill = 250;
  const ar = (R - L) / 2;
  const ay = top + ar;
  // Paper over everything outside the window.
  b.knock("things", [[0, 0], [L, 0], [L, h], [0, h]]);
  b.knock("things", [[R, 0], [w, 0], [w, h], [R, h]]);
  b.knock("things", [[L, sill], [R, sill], [R, h], [L, h]]);
  const arch: Pt[] = [];
  for (let a = Math.PI; a >= 0; a -= 0.05) arch.push([w / 2 + Math.cos(a) * ar, ay - Math.sin(a) * ar]);
  arch.push([R, ay]);
  b.knock("things", [[L, 0], [R, 0], [R, ay], ...arch.slice().reverse(), [L, ay]]);
  // The frame: an outer and inner line, glazing bars, a deep sill.
  const ring = (d: number, wd: number) => {
    const pts: Pt[] = [[L - d, sill]];
    for (let a = Math.PI; a >= -0.001; a -= 0.04) pts.push([w / 2 + Math.cos(a) * (ar + d), ay - Math.sin(a) * (ar + d)]);
    pts.push([R + d, sill]);
    b.line("things", pts, wd);
  };
  ring(0, 1.2);
  ring(12, 1);
  for (let k = 1; k < 12; k++) {
    // Shade on the left reveal.
    const d = k;
    b.line("things", [[L - d, sill], [L - d, ay]], 0.4, 0.6);
  }
  b.line("things", [[w / 2, top + 2], [w / 2, sill]], 1.4);
  b.line("things", [[L, 150], [R, 150]], 1.4);
  b.line("things", [[L - 30, sill], [R + 30, sill], [R + 38, sill + 10], [L - 38, sill + 10], [L - 30, sill]], 1.1);
  for (let x = L - 34; x < R + 34; x += 3) b.line("things", [[x, sill + 2], [x + 3, sill + 9]], 0.4, 0.7);
  // Curtains gathered at each side.
  for (const side of [-1, 1]) {
    const x0 = side < 0 ? L - 16 : R + 16;
    for (let k = 0; k < 7; k++) {
      const pts: Pt[] = [];
      for (let y = top - 6; y <= sill - 4; y += 6) {
        const t = (y - top) / (sill - top);
        pts.push([x0 + side * (k * 4 + 6 * Math.sin(t * Math.PI)) * (0.6 + t * 0.6) + Math.sin(y * 0.15 + k) * 1.2, y]);
      }
      b.line("things", pts, k === 0 ? 1 : 0.5, 0.85);
    }
  }
  // A candle and a cup on the sill.
  const cx = R - 60;
  body(b, [[cx - 6, sill], [cx - 6, sill - 34], [cx + 6, sill - 34], [cx + 6, sill]], 2, 0.55);
  b.line("sun", [[cx, sill - 37], [cx - 3.5, sill - 44], [cx, sill - 56], [cx + 3.5, sill - 44], [cx, sill - 37]], 0.9);
  for (let k = 0; k < 18; k++) {
    const a = (k / 18) * Math.PI * 2;
    b.line("glow", [[cx + Math.cos(a) * 13, sill - 46 + Math.sin(a) * 13], [cx + Math.cos(a) * (19 + r() * 6), sill - 46 + Math.sin(a) * (19 + r() * 6)]], 0.45, 0.7);
  }
  const ux = L + 70;
  body(b, [[ux - 12, sill], [ux - 14, sill - 20], [ux + 14, sill - 20], [ux + 12, sill]], 2, 0.55);
  b.arc("things", ux + 16, sill - 11, 6, -Math.PI / 2, Math.PI / 2, 0.9);
  for (let k = 0; k < 3; k++) {
    const pts: Pt[] = [];
    for (let j = 0; j < 8; j++) pts.push([ux - 6 + k * 6 + Math.sin(j * 0.9 + k) * 2, sill - 24 - j * 2.4]);
    b.line("cloud", pts, 0.5, 0.7);
  }
  const top2 = b.strokes();
  return { width: w, height: h, focus: night.focus, strokes: [...night.strokes, ...top2] };
}

const HARBOR_SUN = 0.78;

/** A lake under a low sun, a sailboat and its reflection. */
function harbor(b: Batch, g: Ground) {
  const { w, h, r } = g;
  const shore = h * 0.7;
  b.knock("things", [[0, shore], [w, shore], [w, h], [0, h]]);
  b.line("land", [[w * 0.04, shore], [w * 0.96, shore]], 0.9);
  // Ripples: short strokes, longer and further apart toward us; a sun path down the middle.
  for (let y = shore + 3; y < h - 2; y += 2 + ((y - shore) / (h - shore)) * 4) {
    const t = (y - shore) / (h - shore);
    let x = w * 0.06 + r() * 20;
    while (x < w * 0.94) {
      const len = 6 + t * 30 + r() * 20;
      const nearSun = Math.abs(x - w * HARBOR_SUN) < 60 * (1 - t * 0.3);
      if (r() < (nearSun ? 0.9 : 0.42)) b.line("things", [[x, y], [x + len, y]], nearSun ? 0.7 : 0.45, nearSun ? 0.95 : 0.75);
      x += len + 6 + r() * 26;
    }
  }
  // The boat.
  const bx = w * 0.33;
  const by = shore + 22;
  body(b, [[bx - 46, by - 8], [bx + 50, by - 8], [bx + 36, by + 4], [bx - 36, by + 4]], 2, 0.5);
  b.line("things", [[bx, by - 8], [bx, by - 108]], 1.1);
  const main: Pt[] = [[bx + 2, by - 104], [bx + 2, by - 12], [bx + 44, by - 12]];
  b.knock("things", main);
  b.line("things", [...main, main[0]], 0.9);
  for (let y = by - 98; y < by - 13; y += 3) {
    const t = (y - (by - 104)) / 92;
    b.line("things", [[bx + 4, y], [bx + 2 + 42 * t - 2, y]], 0.4, 0.6);
  }
  const jib: Pt[] = [[bx - 2, by - 96], [bx - 2, by - 12], [bx - 40, by - 12]];
  b.knock("things", jib);
  b.line("things", [...jib, jib[0]], 0.9);
  for (let k = 0; k < 6; k++) {
    const y = by + 8 + k * 5;
    b.line("things", [[bx - 30 + Math.sin(k) * 4, y], [bx + 30 + Math.cos(k) * 4, y]], 0.5, 0.8 - k * 0.1);
  }
  // Two gulls.
  for (const [gx, gy, s] of [
    [w * 0.18, h * 0.22, 6],
    [w * 0.23, h * 0.17, 4.5],
  ] as [number, number, number][]) {
    b.line("things", [[gx - s, gy - 1], [gx - s / 3, gy - s / 2], [gx, gy]], 0.7);
    b.line("things", [[gx, gy], [gx + s / 3, gy - s / 2], [gx + s, gy - 1]], 0.7);
  }
  void cloud;
}

/** A path through a fence, its gate swung open toward us. */
function gate(b: Batch, g: Ground) {
  const { w, h, r } = g;
  const cx = w * 0.5;
  const fy = h * 0.86;
  // The path: two edges from the foot of the plate to a point below the sun.
  const edge = (side: number) => (t: number): Pt => [cx + side * (5 + t * t * 105) + Math.sin(t * 3) * 14 * t, h * 0.64 + (h - h * 0.64) * t];
  const ground: Pt[] = [];
  for (let t = 0.12; t <= 1.001; t += 0.04) ground.push(edge(-1)(t));
  for (let t = 1; t >= 0.12; t -= 0.04) ground.push(edge(1)(t));
  b.knock("things", ground);
  b.line("things", ground.slice(0, ground.length / 2), 0.9);
  b.line("things", ground.slice(ground.length / 2), 0.9);
  for (let t = 0.3; t < 1; t += 0.07) {
    const [x0, y] = edge(-1)(t);
    const [x1] = edge(1)(t);
    if (r() < 0.6) b.line("things", [[x0 + 6 + r() * 10, y], [x0 + 10 + r() * 16, y]], 0.4, 0.7);
    if (r() < 0.6) b.line("things", [[x1 - 10 - r() * 16, y], [x1 - 6 - r() * 10, y]], 0.4, 0.7);
  }
  // The fence: posts and two rails each side, stopping at the gateposts.
  const [lgx] = edge(-1)(0.86);
  const [rgx] = edge(1)(0.86);
  for (const side of [-1, 1]) {
    const gx = side < 0 ? lgx - 6 : rgx + 6;
    const far = side < 0 ? w * 0.08 : w * 0.92;
    for (let k = 0; k <= 7; k++) {
      const x = gx + ((far - gx) * k) / 7;
      const ph = k === 0 ? 40 : 30 - k * 1.6;
      body(b, [[x - 3, fy + 4], [x - 3, fy - ph], [x + 3, fy - ph - 2], [x + 3, fy + 4]], 2, 0.5);
    }
    for (const rail of [18, 6]) b.line("things", [[gx, fy - rail], [far, fy - rail + 2]], 0.9);
  }
  // The gate, swung open on the right post: a parallelogram seen from its edge.
  const hx = rgx + 6;
  const gw = 64;
  const leaf: Pt[] = [
    [hx, fy - 34],
    [hx + gw * 0.55, fy - 26],
    [hx + gw * 0.55, fy + 10],
    [hx, fy + 2],
  ];
  b.knock("things", leaf);
  b.line("things", [...leaf, leaf[0]], 1);
  for (const t of [0.2, 0.55, 0.85]) b.line("things", [[hx, fy - 34 + 36 * t], [hx + gw * 0.55, fy - 26 + 36 * t]], 0.8);
  b.line("things", [[hx, fy + 2], [hx + gw * 0.55, fy - 26]], 0.8);
}

/** Draws a story plate. */
export function story(kind: Story, seed = 11): Plate {
  switch (kind) {
    case "fields":
      return engrave({ scene: "dawn", seed, sunX: 0.5, decorate: fields });
    case "windmill":
      return engrave({ scene: "dawn", seed: seed + 3, sunX: 0.66, rays: "long", clouds: [[0.1, 0.3, 0.8], [0.88, 0.3, 0.9], [0.45, 0.16, 0.6]], decorate: windmill });
    case "dusk":
      return engrave({ scene: "dawn", seed: seed + 7, sunX: 0.74, sunScale: 1.35, rays: "short", dayStars: 26, clouds: [[0.55, 0.22, 0.7], [0.92, 0.42, 0.8]], decorate: dusk });
    case "window":
      return windowScene(seed);
    case "gate":
      return engrave({ scene: "dawn", seed: seed + 9, sunX: 0.5, decorate: gate });
    case "harbor":
      return engrave({ scene: "dawn", seed: seed + 5, sunX: HARBOR_SUN, sunScale: 1.1, rays: "short", clouds: [[0.15, 0.3, 0.8], [0.5, 0.2, 0.7]], decorate: harbor });
  }
}
