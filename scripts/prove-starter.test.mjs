import { describe, expect, it } from "vitest";
import { proofFrom } from "./prove-starter.mjs";

const trial = (job, attempt, ending = "pass", seconds = 5) => ({ model: "engine::A", kit: "starter", job, attempt, ending, seconds });
const run = {
  cancelled: false,
  chip: "Apple M4 Pro",
  memory: "48 GB",
  startedAt: "2026-12-24T10:00:00Z",
  kits: [{ id: "starter", hash: "abc" }],
  models: [{ model: "engine::A", engine: { version: "b1", context: 8192 } }, { model: "engine::B" }],
  trials: [trial("hello", 1), trial("hello", 2, "fail"), trial("file", 1, "fail", 9), trial("file", 2, "stuck", 7)],
};

describe("proofFrom", () => {
  it("counts passes, and names jobs that failed more than once", () => {
    expect(proofFrom(run, "A")).toEqual({
      engine: "b1",
      context: 8192,
      gate: "abc",
      jobs: 2,
      tries: 4,
      passed: 1,
      weak: ["file"],
      medianSeconds: 7,
      mac: "Apple M4 Pro, 48 GB",
      date: "2026-12-24",
    });
  });

  it("refuses a run that proves nothing", () => {
    expect(() => proofFrom(run, "C")).toThrow("No run");
    expect(() => proofFrom(run, "B")).toThrow("which engine");
    expect(() => proofFrom({ ...run, cancelled: true }, "A")).toThrow("finished");
    expect(() => proofFrom({ ...run, kits: [{ id: "writing", hash: "x" }] }, "A")).toThrow("finished");
  });
});
