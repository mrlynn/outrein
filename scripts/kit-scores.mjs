#!/usr/bin/env node
// Adds the scores of a job kits run to the ones the Model hub shows before a
// download. Only for full runs: every kit, three tries a job, a clean data folder.
//
//   outrein --data-dir /tmp/clean kits run -m MODEL --bench bench --out /tmp/run
//   node scripts/kit-scores.mjs /tmp/run/results.json
//
// A new model gets its Ollama name. Add the other names it goes by to `names`
// by hand, once you have checked that they are the same weights.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = new URL("../", import.meta.url);

/** Job titles by kit and job id, read from the kits. */
export function titlesFrom(kits) {
  const titles = {};
  for (const [kit, toml] of Object.entries(kits)) {
    titles[kit] = Object.fromEntries([...toml.matchAll(/^\[\[jobs\]\]\nid = "(.+)"\ntitle = "(.+)"$/gm)].map((m) => [m[1], m[2]]));
  }
  return titles;
}

/** One entry for each model in a run. */
export function entriesFrom(run, titles) {
  return run.models.map(({ model, sizeBytes, repro }) => {
    const kits = {};
    for (const score of run.scores.filter((s) => s.model === model)) {
      const tries = run.trials.filter((t) => t.model === model && t.kit === score.kit);
      const failed = new Set(tries.filter((t) => t.ending !== "pass").map((t) => t.job));
      kits[score.kit] = {
        jobs: score.jobs,
        always: score.always,
        sometimes: score.sometimes,
        tries: Math.max(...tries.map((t) => t.attempt)),
        seconds: Math.round(score.medianSeconds),
        missed: Object.keys(titles[score.kit]).filter((id) => failed.has(id)).map((id) => titles[score.kit][id]),
      };
    }
    const name = model.split("::").pop();
    return {
      model: name,
      names: [name.replace(/:latest$/, "")],
      quant: repro.quantization,
      bytes: sizeBytes,
      mac: `${run.chip}, ${run.memory}`,
      date: run.startedAt.slice(0, 10),
      kits,
    };
  });
}

/** The new scores in place of older ones, keeping the names someone checked. */
export function merge(old, entries) {
  const kept = old.filter((o) => !entries.some((e) => e.model === o.model));
  const fresh = entries.map((e) => ({ ...e, names: old.find((o) => o.model === e.model)?.names ?? e.names }));
  return [...kept, ...fresh].sort((a, b) => a.model.localeCompare(b.model));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const file = process.argv[2];
  if (!file) {
    console.error("Usage: node scripts/kit-scores.mjs RESULTS.json");
    process.exit(2);
  }
  const dir = new URL("src-tauri/kits/", root);
  const kits = Object.fromEntries(readdirSync(dir).filter((f) => f.endsWith(".toml")).map((f) => [f.slice(0, -5), readFileSync(new URL(f, dir), "utf8")]));
  const run = JSON.parse(readFileSync(file, "utf8"));
  const missing = Object.keys(kits).filter((k) => !run.kits.some((r) => r.id === k));
  if (run.cancelled || missing.length) {
    console.error(run.cancelled ? "That run was stopped before the end." : `That run left out: ${missing.join(", ")}.`);
    process.exit(1);
  }
  const out = new URL("src/discover/kitScores.json", root);
  let old = [];
  try {
    old = JSON.parse(readFileSync(out, "utf8"));
  } catch (e) {
    if (e.code !== "ENOENT") throw e;
  }
  const entries = entriesFrom(run, titlesFrom(kits));
  writeFileSync(out, `${JSON.stringify(merge(old, entries), null, 2)}\n`);
  console.log(`${fileURLToPath(out)}: ${entries.map((e) => e.model).join(", ")}`);
}
