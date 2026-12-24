import type { GgufFile, GgufRequest } from "../api";

const SHARD = /^(.*)-(\d{5})-of-(\d{5})\.gguf$/i;

function base(path: string): string {
  return path.split("/").pop() ?? path;
}

export function isProjector(path: string): boolean {
  return base(path).toLowerCase().startsWith("mmproj");
}

/** A draft model that speeds up the main one (`MTP/mtp-….gguf`) and can't chat alone. */
export function isDraft(path: string): boolean {
  const name = base(path).toLowerCase();
  return /(^|\/)mtp\//i.test(path) || /^(mtp|dspark|dflash)-/.test(name) || name.includes("-draft");
}

/** A lookup table some models are published without (`ple-….gguf`); it can't chat. */
export function isTable(path: string): boolean {
  const name = base(path);
  return /(^|\/)(ple|engram)\//i.test(path) || /^ple-/i.test(name) || /-PLE-[A-Z]*\d\w*\.gguf$/i.test(name);
}

/** True for a version whose publisher left out the lookup table it needs. */
export function lacksTable(path: string): boolean {
  return /(^|[-_./])no-?ple([-_./]|$)/i.test(path);
}

/** A name the engine accepts: letters, digits, dash, underscore, dot; no leading dot. */
function engineName(stem: string): string {
  const clean = stem.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[.-]+/, "");
  return clean.slice(0, 120) || "model";
}

/**
 * What the built-in engine downloads for one GGUF file of a repo: every shard
 * when the model is split, and the repo's vision projector (`mmproj`, F16
 * preferred) when it has one. Null for a projector, a draft model
 * or a lookup table on its own.
 */
export function ggufRequestFor(repo: string, file: GgufFile, all: GgufFile[]): GgufRequest | null {
  if (isProjector(file.filename) || isDraft(file.filename) || isTable(file.filename)) return null;
  let files = [file.filename];
  let stem = base(file.filename).replace(/\.gguf$/i, "");
  const shard = base(file.filename).match(SHARD);
  if (shard) {
    const prefix = file.filename.slice(0, file.filename.length - base(file.filename).length) + shard[1];
    files = all
      .map((f) => f.filename)
      .filter((f) => {
        const m = base(f).match(SHARD);
        return m && f.startsWith(prefix) && m[3] === shard[3];
      })
      .sort();
    stem = shard[1];
  }
  const projectors = all.filter((f) => isProjector(f.filename));
  const projector = projectors.find((f) => /f16/i.test(f.filename) && !/bf16/i.test(f.filename)) ?? projectors[0];
  if (projector) files.push(projector.filename);
  return { name: engineName(stem), repo, files };
}

/** Bytes the request downloads, when the listing gave every size. */
export function requestBytes(request: GgufRequest, all: GgufFile[]): number | null {
  let total = 0;
  for (const name of request.files) {
    const size = all.find((f) => f.filename === name)?.size;
    if (size == null) return null;
    total += size;
  }
  return total;
}
