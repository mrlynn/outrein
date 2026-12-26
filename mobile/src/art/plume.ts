/**
 * One of Pip's feathers, engraved. It is drawn stroke by stroke, like the land
 * in src/art/land.ts, and barred like a wren's. The quill is at the left and the
 * strokes are in order along the shaft, so a feather can be inked from the quill
 * to the tip: that is how the app shows progress, and how you say yes.
 */
import { Batch, f, rng, type Stroke } from "../../../src/art/engrave";

export const FEATHER_W = 320;
export const FEATHER_H = 104;
/** Where the vane starts and ends along the shaft, 0 at the quill to 1 at the tip. */
const VANE = [0.2, 0.985] as const;

type P = [number, number];

/** The shaft: a shallow bow, rising towards the tip. */
export function shaftAt(t: number): P {
  return [6 + t * 306, 74 - 30 * t - 15 * Math.sin(Math.PI * t)];
}

function frame(t: number) {
  const [x, y] = shaftAt(t);
  const [x1, y1] = shaftAt(t + 0.002);
  const len = Math.hypot(x1 - x, y1 - y);
  const along: P = [(x1 - x) / len, (y1 - y) / len];
  return { at: [x, y] as P, along, out: [along[1], -along[0]] as P };
}

/** How far the vane reaches from the shaft at t. The leading side is the narrower one. */
export function reach(t: number, side: 1 | -1): number {
  const k = (t - VANE[0]) / (VANE[1] - VANE[0]);
  if (k <= 0 || k >= 1) return 0;
  return (side === 1 ? 25 : 35) * Math.pow(Math.sin(Math.PI * Math.pow(k, 0.62)), 0.62) * (1 - 0.22 * k);
}

/** Dark bars across the vane, as on Pip's wing. */
const barred = ([x]: P, d: number) => Math.sin(x * 0.158 + d * 0.9) > 0.3;

export interface FeatherPlate {
  strokes: Stroke[];
  /** The closed outline of the vane, to clear what lies behind the feather. */
  body: string;
}

export function feather(seed = 7, detail: "fine" | "small" = "fine"): FeatherPlate {
  const r = rng(seed);
  for (let i = 0; i < 5; i++) r();
  const b = new Batch();
  const fine = detail === "fine";
  const outline: Record<1 | -1, P[]> = { [1]: [], [-1]: [] };

  for (const side of [1, -1] as const) {
    // Barbs hook together in tufts. Between two tufts the vane parts a little.
    let t = VANE[0] + 0.012;
    while (t < VANE[1] - 0.004) {
      const tuft = (fine ? 0.055 : 0.11) + r() * 0.07;
      const end = Math.min(t + tuft, VANE[1]);
      const step = fine ? 0.0062 : 0.024;
      const parted = 0.05 + r() * 0.14;
      const edge: P[] = [];
      for (let s = t; s < end; s += step) {
        const k = (s - t) / (end - t);
        const { at, along, out } = frame(s);
        // The first and last barbs of a tuft fall short, which leaves the notch.
        const notch = 1 - parted * Math.pow(Math.abs(k - 0.5) * 2, 5);
        const w = reach(s, side) * notch * (0.985 + r() * 0.03);
        if (w < 1.2) continue;
        const sweep = 0.95 + 0.75 * s;
        const pt = (d: number): P => {
          const fwd = w * sweep * (0.72 * d + 0.42 * d * d) - (k - 0.5) * 3.2 * d * d;
          return [at[0] + along[0] * fwd + out[0] * side * w * d, at[1] + along[1] * fwd + out[1] * side * w * d];
        };
        const line: P[] = [];
        for (let i = 0; i <= 7; i++) line.push(pt(i / 7));
        b.line("things", line, fine ? 0.55 : 2.6, fine ? 0.8 : 1);
        // The second cut: bars, and the shade where the barbs meet the shaft.
        if (fine) {
          let run: P[] = [];
          for (let i = 0; i <= 16; i++) {
            const d = i / 16;
            if (d < 0.13 || barred(pt(d), d)) run.push(pt(d));
            else if (run.length) {
              b.line("things", run, 1.35, 0.95);
              run = [];
            }
          }
          if (run.length) b.line("things", run, 1.35, 0.95);
        }
        edge.push(pt(1));
      }
      if (edge.length > 2) {
        if (fine) b.line("things", edge, 0.6, 0.75);
        outline[side].push(...edge);
      }
      t = end + (fine ? 0.004 : 0.008);
    }
  }

  // Down at the base: loose, curling barbs that never hooked together.
  for (let i = 0; i < (fine ? 30 : 7); i++) {
    const s = 0.135 + (i / (fine ? 30 : 7)) * 0.1;
    const { at, along, out } = frame(s);
    const side = i % 2 ? 1 : -1;
    const w = (5 + r() * 8) * (0.5 + (s - 0.13) * 7);
    const curl = 2 + r() * 5;
    const line: P[] = [];
    for (let j = 0; j <= 7; j++) {
      const d = j / 7;
      const fwd = w * 0.75 * d + Math.sin(d * 3.4) * curl * d;
      line.push([at[0] + along[0] * fwd + out[0] * side * w * d, at[1] + along[1] * fwd + out[1] * side * w * d]);
    }
    b.line("things", line, fine ? 0.5 : 1.8, 0.7);
  }

  // The shaft, paper-white between two lines, thick at the quill and fine at the tip.
  const upper: P[] = [];
  const lower: P[] = [];
  for (let i = 0; i <= 60; i++) {
    const s = i / 60;
    const { at, out } = frame(s);
    const half = i === 0 ? 0.2 : (fine ? 2.1 : 3) * Math.pow(1 - s, 0.7) + 0.25;
    upper.push([at[0] + out[0] * half, at[1] + out[1] * half]);
    lower.push([at[0] - out[0] * half, at[1] - out[1] * half]);
  }
  b.knock("water", [...upper, ...lower.reverse()]);
  lower.reverse();
  b.line("water", upper, fine ? 0.6 : 2, 0.9);
  b.line("water", lower, fine ? 1 : 2.6, 1);

  const ring = [shaftAt(VANE[0]), ...outline[1], shaftAt(1), ...[...outline[-1]].reverse()];
  const body = `M${ring.map(([x, y]) => `${f(x)} ${f(y)}`).join("L")}Z`;
  return { strokes: b.strokes(), body };
}
