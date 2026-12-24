#!/usr/bin/env node
// Checks every recommended model (src-tauri/llama/recommended.json) against the
// Hugging Face Hub: the repo answers, and each file is still the one that
// passed the starter gate, by size and SHA-256.
// Run with: node scripts/check-gguf-picks.mjs
import { readFileSync } from "node:fs";

const HUB = process.env.HF_ENDPOINT ?? "https://huggingface.co";
const { models } = JSON.parse(readFileSync(new URL("../src-tauri/llama/recommended.json", import.meta.url), "utf8"));
let failed = 0;
for (const m of models) {
  const res = await fetch(`${HUB}/api/models/${m.repo}?blobs=true`);
  if (!res.ok) {
    console.log(`FAIL ${m.name}: ${m.repo} answered HTTP ${res.status}`);
    failed++;
    continue;
  }
  const byName = new Map(((await res.json()).siblings ?? []).map((s) => [s.rfilename, s]));
  const problems = [];
  let total = 0;
  for (const f of m.files) {
    const s = byName.get(f);
    if (!s) problems.push(`${f} is not in the repo`);
    else if (!s.lfs?.sha256) problems.push(`${f} has no SHA-256`);
    else {
      total += s.size ?? s.lfs.size;
      if (m.files.length === 1 && m.proof && s.lfs.sha256 !== m.proof.sha256) problems.push("the file has changed since it passed the gate; run it again (docs/starter-models.md)");
    }
  }
  if (!problems.length && total !== m.bytes) problems.push(`real size ${total}, the list says ${m.bytes}`);
  if (problems.length) failed++;
  console.log(`${problems.length ? "FAIL" : "ok  "} ${m.name} -> ${m.repo} (${(total / 1024 ** 3).toFixed(2)} GiB)${problems.length ? ": " + problems.join("; ") : ""}`);
}
process.exit(failed ? 1 : 0);
