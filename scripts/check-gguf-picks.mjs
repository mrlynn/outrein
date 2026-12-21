#!/usr/bin/env node
// Checks every built-in engine suggestion (GGUF_PICKS in src/ui/recommend.ts)
// against the Hugging Face Hub: the repo answers, each file is listed with a
// SHA-256, and the real size is close to the size the app shows.
// Run with: node --experimental-strip-types scripts/check-gguf-picks.mjs
import { GGUF_PICKS } from "../src/ui/recommend.ts";

const HUB = process.env.HF_ENDPOINT ?? "https://huggingface.co";
let failed = 0;
for (const [ollama, pick] of Object.entries(GGUF_PICKS)) {
  const res = await fetch(`${HUB}/api/models/${pick.repo}?blobs=true`);
  if (!res.ok) {
    console.log(`FAIL ${ollama}: ${pick.repo} answered HTTP ${res.status}`);
    failed++;
    continue;
  }
  const listing = await res.json();
  const byName = new Map((listing.siblings ?? []).map((s) => [s.rfilename, s]));
  let total = 0;
  const problems = [];
  for (const f of pick.files) {
    const s = byName.get(f);
    if (!s) problems.push(`${f} is not in the repo`);
    else if (!s.lfs?.sha256) problems.push(`${f} has no SHA-256`);
    else total += s.size ?? s.lfs.size;
  }
  const off = pick.sizeBytes ? Math.abs(total - pick.sizeBytes) / pick.sizeBytes : 0;
  if (!problems.length && off > 0.15) problems.push(`real size ${(total / 1024 ** 3).toFixed(1)} GiB, app says ${(pick.sizeBytes / 1024 ** 3).toFixed(1)} GiB`);
  if (problems.length) failed++;
  console.log(`${problems.length ? "FAIL" : "ok  "} ${ollama} -> ${pick.repo} (${(total / 1024 ** 3).toFixed(2)} GiB)${problems.length ? ": " + problems.join("; ") : ""}`);
}
process.exit(failed ? 1 : 0);
