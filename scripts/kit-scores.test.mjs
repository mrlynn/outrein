import { expect, it } from "vitest";
import { entriesFrom, merge, titlesFrom } from "./kit-scores.mjs";

const TITLES = titlesFrom({ writing: '[[jobs]]\nid = "a"\ntitle = "Job A"\n\n[[jobs]]\nid = "b"\ntitle = "Job B"\n' });
const RUN = {
  startedAt: "2026-12-23T20:27:23Z",
  chip: "Apple M4 Pro",
  memory: "48 GB",
  models: [{ model: "ollama::m:latest", sizeBytes: 5, repro: { quantization: "Q4_K_M" } }],
  scores: [{ model: "ollama::m:latest", kit: "writing", jobs: 2, always: 1, sometimes: 1, medianSeconds: 6.6 }],
  trials: [
    { model: "ollama::m:latest", kit: "writing", job: "a", attempt: 1, ending: "pass" },
    { model: "ollama::m:latest", kit: "writing", job: "b", attempt: 1, ending: "pass" },
    { model: "ollama::m:latest", kit: "writing", job: "a", attempt: 2, ending: "pass" },
    { model: "ollama::m:latest", kit: "writing", job: "b", attempt: 2, ending: "timeout" },
  ],
};

it("turns a run into one entry a model", () => {
  expect(entriesFrom(RUN, TITLES)).toEqual([
    { model: "m:latest", names: ["m"], quant: "Q4_K_M", bytes: 5, mac: "Apple M4 Pro, 48 GB", date: "2026-12-23", kits: { writing: { jobs: 2, always: 1, sometimes: 1, tries: 2, seconds: 7, missed: ["Job B"] } } },
  ]);
});

it("replaces a model's scores and keeps its checked names", () => {
  const old = [{ model: "z" }, { model: "m:latest", names: ["m", "M-7B"], kits: {} }];
  const next = merge(old, entriesFrom(RUN, TITLES));
  expect(next.map((e) => e.model)).toEqual(["m:latest", "z"]);
  expect(next[0].names).toEqual(["m", "M-7B"]);
  expect(next[0].kits.writing.always).toBe(1);
});
