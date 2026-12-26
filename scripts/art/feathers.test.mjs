import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";
import { expect, it } from "vitest";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const dir = join(root, "src/art/feathers");
const names = ["primary", "covert", "tail", "down", "quill"];

function digest(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function readPng(path) {
  const buf = readFileSync(path);
  expect(buf.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]))).toBe(true);
  let offset = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 0;
  let colorType = 0;
  const idat = [];
  while (offset < buf.length) {
    const length = buf.readUInt32BE(offset);
    const type = buf.subarray(offset + 4, offset + 8).toString("ascii");
    const data = buf.subarray(offset + 8, offset + 8 + length);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      bitDepth = data[8];
      colorType = data[9];
    } else if (type === "IDAT") {
      idat.push(data);
    } else if (type === "IEND") {
      break;
    }
    offset += 12 + length;
  }
  expect(bitDepth).toBe(8);
  expect(colorType).toBe(6);
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  const rgba = Buffer.alloc(height * stride);
  let src = 0;
  for (let y = 0; y < height; y++) {
    const filter = raw[src++];
    const row = raw.subarray(src, src + stride);
    src += stride;
    const dest = y * stride;
    const prev = y === 0 ? null : rgba.subarray(dest - stride, dest);
    for (let i = 0; i < stride; i++) {
      const left = i >= 4 ? rgba[dest + i - 4] : 0;
      const up = prev ? prev[i] : 0;
      const upLeft = prev && i >= 4 ? prev[i - 4] : 0;
      let value = row[i];
      if (filter === 1) value = (value + left) & 255;
      else if (filter === 2) value = (value + up) & 255;
      else if (filter === 3) value = (value + Math.floor((left + up) / 2)) & 255;
      else if (filter === 4) {
        const p = left + up - upLeft;
        const pa = Math.abs(p - left);
        const pb = Math.abs(p - up);
        const pc = Math.abs(p - upLeft);
        const pr = pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft;
        value = (value + pr) & 255;
      } else if (filter !== 0) {
        throw new Error(`unsupported PNG filter ${filter} in ${path}`);
      }
      rgba[dest + i] = value;
    }
  }
  return { width, height, rgba };
}

it("keeps the checked-in feather plates in step with the manifest", () => {
  const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  expect(manifest.source).toBe("scripts/art/feathers-reference.jpg");
  expect(existsSync(join(root, manifest.source))).toBe(true);
  expect(existsSync(join(root, "scripts/art/feathers-reference.jpg.b64"))).toBe(false);
  for (const [name, hash] of Object.entries(manifest.files)) {
    expect(digest(join(dir, name)), name).toBe(hash);
  }
});

it("cuts each feather with transparent paper and empty corners", () => {
  for (const name of names) {
    for (const file of [`${name}.png`, `${name}-light.png`, `${name}-dark.png`]) {
      const { width, height, rgba } = readPng(join(dir, file));
      const alpha = [];
      for (let i = 3; i < rgba.length; i += 4) alpha.push(rgba[i]);
      expect(Math.min(...alpha), file).toBe(0);
      expect(Math.max(...alpha), file).toBe(255);
      const corners = [
        rgba[3],
        rgba[(width - 1) * 4 + 3],
        rgba[(height - 1) * width * 4 + 3],
        rgba[(height * width - 1) * 4 + 3],
      ];
      expect(corners, file).toEqual([0, 0, 0, 0]);
    }
  }
});

it("cuts the same plates twice from the reference sheet", () => {
  const out = execFileSync("python3", ["scripts/art/feathers.py", "--check"], {
    cwd: root,
    encoding: "utf8",
    timeout: 120_000,
  });
  expect(out).toContain("deterministic");
}, 120_000);
