import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";

const LAYERS = join(dirname(fileURLToPath(import.meta.url)), "layers");

function paeth(a: number, b: number, c: number) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

/** Decode an 8-bit RGBA PNG. Layer files are written that way by the cut script. */
function readRgba(path: string) {
  const buf = readFileSync(path);
  if (buf.subarray(0, 8).toString("binary") !== "\x89PNG\r\n\x1a\n") throw new Error(`not a png: ${path}`);
  let offset = 8;
  let width = 0;
  let height = 0;
  const idat: Buffer[] = [];
  while (offset < buf.length) {
    const length = buf.readUInt32BE(offset);
    const type = buf.subarray(offset + 4, offset + 8).toString("ascii");
    const data = buf.subarray(offset + 8, offset + 8 + length);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      if (data[8] !== 8 || data[9] !== 6) throw new Error(`expected 8-bit RGBA: ${path}`);
    } else if (type === "IDAT") idat.push(data);
    else if (type === "IEND") break;
    offset += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  const out = Buffer.alloc(height * stride);
  let src = 0;
  for (let y = 0; y < height; y++) {
    const filter = raw[src++];
    const row = raw.subarray(src, src + stride);
    src += stride;
    const dest = y * stride;
    const prev = (y - 1) * stride;
    for (let x = 0; x < stride; x++) {
      const left = x >= 4 ? out[dest + x - 4] : 0;
      const up = y > 0 ? out[prev + x] : 0;
      const upLeft = y > 0 && x >= 4 ? out[prev + x - 4] : 0;
      const value = row[x];
      let recon = value;
      if (filter === 1) recon = (value + left) & 255;
      else if (filter === 2) recon = (value + up) & 255;
      else if (filter === 3) recon = (value + ((left + up) >> 1)) & 255;
      else if (filter === 4) recon = (value + paeth(left, up, upLeft)) & 255;
      else if (filter !== 0) throw new Error(`unsupported filter ${filter}`);
      out[dest + x] = recon;
    }
  }
  return { width, height, data: out };
}

function over(dst: Buffer, src: Buffer) {
  for (let i = 0; i < dst.length; i += 4) {
    const sa = src[i + 3] / 255;
    const da = dst[i + 3] / 255;
    const outA = sa + da * (1 - sa);
    if (outA <= 0) {
      dst[i] = dst[i + 1] = dst[i + 2] = dst[i + 3] = 0;
      continue;
    }
    dst[i] = Math.round((src[i] * sa + dst[i] * da * (1 - sa)) / outA);
    dst[i + 1] = Math.round((src[i + 1] * sa + dst[i + 1] * da * (1 - sa)) / outA);
    dst[i + 2] = Math.round((src[i + 2] * sa + dst[i + 2] * da * (1 - sa)) / outA);
    dst[i + 3] = Math.round(outA * 255);
  }
}

describe("pip layer recomposite", () => {
  it("stacks the rest layers back onto frame 0", () => {
    const frame = readRgba(join(LAYERS, "frame0.png"));
    const canvas = Buffer.alloc(frame.data.length);
    for (const name of ["tail", "body", "feet", "wing", "head"]) {
      const layer = readRgba(join(LAYERS, `${name}.png`));
      expect(layer.width).toBe(627);
      expect(layer.height).toBe(627);
      over(canvas, layer.data);
    }
    let max = 0;
    let sum = 0;
    let live = 0;
    for (let i = 0; i < canvas.length; i++) {
      const delta = Math.abs(canvas[i] - frame.data[i]);
      if (delta > max) max = delta;
      sum += delta;
      if (frame.data[(i & ~3) + 3] > 0 || canvas[(i & ~3) + 3] > 0) live += 1;
    }
    expect(frame.width).toBe(627);
    expect(max).toBeLessThanOrEqual(1);
    expect(sum / canvas.length).toBeLessThan(0.01);
    expect(live).toBeGreaterThan(100_000);
  });

  it("stacks the live layers back onto frame 0", () => {
    const frame = readRgba(join(LAYERS, "frame0.png"));
    const canvas = Buffer.alloc(frame.data.length);
    for (const name of ["tail", "body", "feet", "wing", "head"]) {
      over(canvas, readRgba(join(LAYERS, `${name}-live.png`)).data);
    }
    let max = 0;
    let sum = 0;
    for (let i = 0; i < canvas.length; i++) {
      const delta = Math.abs(canvas[i] - frame.data[i]);
      if (delta > max) max = delta;
      sum += delta;
    }
    expect(max).toBeLessThanOrEqual(1);
    expect(sum / canvas.length).toBeLessThan(0.01);
  });

  it("fills hidden areas with etched hatching rather than a flat color", () => {
    for (const name of ["body-fill", "head-fill", "wing-fill", "tail-fill"]) {
      const plate = readRgba(join(LAYERS, `${name}.png`));
      let count = 0;
      let sum = 0;
      let sumSq = 0;
      for (let i = 0; i < plate.data.length; i += 4) {
        if (plate.data[i + 3] <= 20) continue;
        const tone = (plate.data[i] + plate.data[i + 1] + plate.data[i + 2]) / 3;
        count += 1;
        sum += tone;
        sumSq += tone * tone;
      }
      expect(count).toBeGreaterThan(500);
      const mean = sum / count;
      const std = Math.sqrt(Math.max(0, sumSq / count - mean * mean));
      expect(std).toBeGreaterThan(8);
    }
  });
});
