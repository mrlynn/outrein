import { Batch, rng } from "./engrave";
import type { Season, TimeOfDay } from "./land";

type Point = [number, number];

// A separate random stream for each plant keeps new marks from moving the landscape.
function leaf(
  b: Batch,
  x: number,
  y: number,
  dx: number,
  dy: number,
  w: number,
) {
  const nx = -dy * w,
    ny = dx * w;
  const tip: Point = [x + dx, y + dy];
  b.solid(
    "trees",
    [
      [x, y],
      [x + dx * 0.42 + nx, y + dy * 0.42 + ny],
      tip,
      [x + dx * 0.6 - nx * 0.65, y + dy * 0.6 - ny * 0.65],
    ],
    0.92,
  );
}

/** Forked boughs, bark cuts and fans of leaves. Bare twigs keep their silhouettes under snow. */
export function bough(
  b: Batch,
  x: number,
  y: number,
  length: number,
  angle: number,
  season: Season,
  seed: number,
) {
  const r = rng(seed);
  function grow(px: number, py: number, len: number, a: number, depth: number) {
    const dx = len * Math.cos(a),
      dy = len * Math.sin(a);
    const tx = px + dx,
      ty = py + dy;
    const bend = (r() - 0.5) * 0.32;
    const mx = px + dx * 0.46 - dy * bend,
      my = py + dy * 0.46 + dx * bend;
    const width = depth === 0 ? 0.55 : len * 0.045;
    const nx = -Math.sin(a) * width,
      ny = Math.cos(a) * width;
    b.solid(
      "trees",
      [
        [px - nx, py - ny],
        [mx - nx * 0.7, my - ny * 0.7],
        [tx, ty],
        [mx + nx * 0.65, my + ny * 0.65],
        [px + nx, py + ny],
      ],
      0.92,
    );
    if (depth >= 2) {
      for (const k of [-1.35, 1.25, 1.6]) {
        b.line(
          "trees",
          [
            [px + nx * k, py + ny * k],
            [mx + nx * k * 0.73, my + ny * k * 0.73],
            [tx, ty],
          ],
          0.55,
          0.9,
        );
      }
    }
    if (depth) {
      grow(tx, ty, len * (0.63 + r() * 0.14), a - 0.24 - r() * 0.48, depth - 1);
      grow(tx, ty, len * (0.61 + r() * 0.14), a + 0.26 + r() * 0.51, depth - 1);
      if (depth > 1)
        grow(mx, my, len * 0.54, a + (r() > 0.5 ? 1 : -1) * 0.96, depth - 1);
    } else if (season !== "winter") {
      for (let i = 0; i < 7; i++) {
        const phi = a + (i - 3) * 0.65;
        const size = (3 + r() * 5) * (season === "summer" ? 1.3 : 1);
        if (season !== "autumn" || i % 2 === 0)
          leaf(b, tx, ty, Math.cos(phi) * size, Math.sin(phi) * size, 0.24);
      }
      if (season === "spring")
        b.arc("trees", tx, ty - 3, 1.6, 0, Math.PI * 2, 0.65);
    }
  }
  grow(x, y, length, angle, 4);
}

/** Arching fern rachises with paired tapered leaflets, and umbels above them. */
export function bank(b: Batch, x: number, y: number, season: Season) {
  const r = rng(x);
  for (let i = -3; i <= 3; i++) {
    const height = (42 + 34 * r()) * (1 - Math.abs(i) * 0.14);
    const reach = i * (15 + r() * 8);
    const pts: Point[] = [];
    for (let j = 0; j <= 15; j++) {
      const t = j / 15;
      const px = x + reach * t * t,
        py = y - height * (2 * t - t * t);
      pts.push([px, py]);
      if (j < 3 || season === "winter") continue;
      const a = Math.atan2(-height * (1 - t), reach * t);
      const len = (1 - t) * 13 + 2;
      for (const side of [-1, 1]) {
        const phi = a + side * (0.85 + r() * 0.32);
        leaf(b, px, py, len * Math.cos(phi), len * Math.sin(phi), 0.16);
      }
    }
    b.line("trees", pts, season === "winter" ? 0.55 : 1, 0.95);
  }
  for (let i = 0; i < 4; i++) {
    const tx = x + r() * 80 - 40,
      ty = y - 48 - r() * 43;
    b.line(
      "trees",
      [
        [x, y],
        [(x + tx) / 2, ty + 22],
        [tx, ty],
      ],
      0.8,
    );
    for (let j = -4; j <= 4; j++) {
      const tip = ty - 10 + j * j * 0.35;
      b.line(
        "trees",
        [
          [tx, ty],
          [tx + j * 2.6, tip],
        ],
        0.45,
        0.9,
      );
      if (season === "winter") continue;
      for (let k = 0; k < 4; k++)
        b.dot("trees", tx + j * 2.6 + r() * 4 - 2, tip - r() * 3, 0.8, 0.95);
    }
  }
}

/** Broken parallel cuts around a clear patch of light on the water. */
export function wavelets(
  b: Batch,
  time: TimeOfDay,
  water: number,
  left: number,
  right: number,
) {
  const r = rng(189);
  for (let y = water + 1; y < 300; y += 1.65) {
    const t = (y - water) / 60;
    const glint = left + (right - left) * (time === "dusk" ? 0.33 : 0.68);
    for (let x = left + 5 + r() * 10; x < right - 20;) {
      const len = 3 + r() * 14 + t * 6;
      if (Math.abs(x - glint) > r() * (26 + t * 65)) {
        b.line(
          "water",
          [
            [x, y],
            [x + len * 0.6, y - r() * 0.9],
            [x + len, y],
          ],
          time === "night" ? 0.85 : 0.55,
          0.85,
        );
      }
      x += len + r() * 9;
    }
  }
}
