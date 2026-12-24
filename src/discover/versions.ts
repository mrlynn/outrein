import type { GgufFile, GgufRequest, ModelProfile, VramFit } from "../api";
import { ggufRequestFor, lacksTable, requestBytes } from "../ui/engineGguf";

const GB = 1024 ** 3;

/** One downloadable version of a model: a quantization of it, from one repo. */
export interface Version {
  /** The name the built-in engine gives it, unique among the versions. */
  key: string;
  repo: string;
  publisher: string;
  quant: string;
  request: GgufRequest;
  /** Everything the download fetches: all shards, and the vision file when there is one. */
  bytes: number | null;
  fit: VramFit | null;
  /** Published without a lookup table it needs. */
  incomplete: boolean;
  /** What `ollama pull` takes for the same version. */
  pullName: string;
}

/** How a download of this size sits in the memory this Mac has for models, with room for the cache. */
export function versionFit(bytes: number | null, budgetGb: number | null): VramFit | null {
  if (!bytes || !budgetGb) return null;
  const budget = budgetGb * GB;
  // Same allowance as vetting.rs need_bytes, so a list row and its versions agree.
  if (bytes + Math.max(bytes / 20, GB / 2) > budget) return "spill";
  return bytes >= budget * 0.75 ? "tight" : "fits";
}

/** Every version the model page can download, smallest first. */
export function versionsOf(profile: ModelProfile, budgetGb: number | null): Version[] {
  const repos: { repo: string; publisher: string | null; files: GgufFile[] }[] =
    profile.gguf.length > 0
      ? [{ repo: profile.id.replace(/^hf:/, ""), publisher: profile.publisher, files: profile.gguf }]
      : profile.variants.map((v) => ({ repo: v.id, publisher: v.publisher, files: v.files }));
  const out: Version[] = [];
  for (const { repo, publisher, files } of repos) {
    const seen = new Set<string>();
    for (const file of files) {
      const request = ggufRequestFor(repo, file, files);
      // Null for vision and draft files. The shards of a split model all give the same request.
      if (!request || seen.has(request.name)) continue;
      seen.add(request.name);
      const bytes = requestBytes(request, files);
      out.push({
        key: `${repo}/${request.name}`,
        repo,
        publisher: publisher ?? repo.split("/")[0],
        quant: file.quant,
        request,
        bytes,
        fit: versionFit(bytes, budgetGb),
        incomplete: lacksTable(request.files[0]),
        pullName: `hf.co/${repo}:${file.quant}`,
      });
    }
  }
  return out.sort((a, b) => (a.bytes ?? Infinity) - (b.bytes ?? Infinity) || a.quant.localeCompare(b.quant));
}

const PREFERRED = ["Q4_K_M", "UD-Q4_K_XL", "MXFP4", "Q5_K_M", "Q4_K_S", "UD-Q4_K_M", "Q6_K", "Q8_0", "Q4_0", "Q3_K_M"];

/**
 * The version to offer first: a 4-bit one when it fits, else the largest that
 * does. Complete versions come before ones that lack a part. When none fits, the smallest, so the page still says how far off it is.
 */
export function pickVersion(all: Version[]): Version | null {
  const whole = all.filter((v) => !v.incomplete);
  const versions = whole.some((v) => v.fit !== "spill") ? whole : all;
  for (const pool of [versions.filter((v) => v.fit === "fits"), versions.filter((v) => v.fit === "tight")]) {
    if (pool.length === 0) continue;
    for (const quant of PREFERRED) {
      const hit = pool.find((v) => v.quant === quant);
      if (hit) return hit;
    }
    return pool[pool.length - 1];
  }
  const unsized = versions.filter((v) => v.fit === null);
  for (const quant of PREFERRED) {
    const hit = unsized.find((v) => v.quant === quant);
    if (hit) return hit;
  }
  return versions[0] ?? null;
}

/** What a quantization costs, in plain words. */
export function quantNote(quant: string): string {
  const q = quant.toUpperCase().replace(/^UD-/, "");
  if (/^(BF16|F16|F32)/.test(q)) return "The original weights, not shrunk";
  const bits = /FP4/.test(q) ? 4 : Number(q.match(/^[A-Z]*(\d)/)?.[1] ?? NaN);
  if (Number.isNaN(bits)) return "";
  if (bits >= 8) return "8-bit: hard to tell from the original";
  if (bits >= 5) return `${bits}-bit: sharper, and larger`;
  if (bits === 4) return "4-bit: the usual balance of size and quality";
  if (bits === 3) return "3-bit: smaller, and a little less exact";
  return `${bits}-bit: smallest, with clearly weaker answers`;
}
