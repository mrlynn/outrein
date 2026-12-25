#!/usr/bin/env node
// Writes a run of the starter gate into the list of recommended models.
//
//   node scripts/prove-starter.mjs RESULTS.json MODEL.gguf
//
// The model has to be in src-tauri/llama/recommended.json already, and the file
// has to be the one that ran: its size and SHA-256 are kept, so a different
// upload under the same name is noticed. A model with a vision file needs that
// beside it, because the size is what a person downloads. See
// docs/starter-models.md.
import { createHash } from "node:crypto";
import { createReadStream, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/** The proof in a results file for the engine's model `gguf`. Throws when the run can't be one. */
export function proofFrom(run, gguf) {
  const facts = run.models.find((m) => m.model === `engine::${gguf}`);
  if (!facts) throw new Error(`No run of engine::${gguf} in those results.`);
  if (!facts.engine) throw new Error("Those results don't say which engine ran.");
  const gate = run.kits.find((k) => k.id === "starter");
  if (!gate || run.cancelled) throw new Error("That isn't a finished run of the starter gate.");
  const tries = run.trials.filter((t) => t.model === facts.model && t.kit === "starter");
  const failed = {};
  for (const t of tries) if (t.ending !== "pass") failed[t.job] = (failed[t.job] ?? 0) + 1;
  const seconds = tries.map((t) => t.seconds).sort((a, b) => a - b);
  return {
    engine: facts.engine.version,
    context: facts.engine.context,
    gate: gate.hash,
    jobs: new Set(tries.map((t) => t.job)).size,
    tries: tries.length,
    passed: tries.filter((t) => t.ending === "pass").length,
    weak: Object.keys(failed).filter((job) => failed[job] > 1).sort(),
    medianSeconds: Math.round(seconds[Math.floor(seconds.length / 2)]),
    mac: `${run.chip}, ${run.memory}`,
    date: run.startedAt.slice(0, 10),
  };
}

async function sha256(file) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest("hex");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [results, file] = process.argv.slice(2);
  if (!results || !file) {
    console.error("Usage: node scripts/prove-starter.mjs RESULTS.json MODEL.gguf");
    process.exit(2);
  }
  const LIST = fileURLToPath(new URL("../src-tauri/llama/recommended.json", import.meta.url));
  const list = JSON.parse(readFileSync(LIST, "utf8"));
  const model = list.models.find((m) => m.files[0] === basename(file));
  if (!model) {
    console.error(`${basename(file)} isn't in ${LIST}. Add the model there first.`);
    process.exit(1);
  }
  const proof = proofFrom(JSON.parse(readFileSync(results, "utf8")), model.gguf);
  model.bytes = model.files.reduce((sum, f) => sum + statSync(join(dirname(file), f)).size, 0);
  model.proof = { ...proof, sha256: await sha256(file) };
  writeFileSync(LIST, `${JSON.stringify(list, null, 2)}\n`);
  console.log(`${model.label}: ${proof.passed} of ${proof.tries} on ${proof.engine}, ${proof.context} tokens of context${proof.weak.length ? `; weak at ${proof.weak.join(", ")}` : ""}`);
}
