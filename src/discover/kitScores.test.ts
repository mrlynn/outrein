import { describe, expect, it } from "vitest";
import type { ModelTests, TestedModel } from "../api";
import { KITS, RUNS, plainName, publishedFor, scoresFor, totals } from "./kitScores";

const here = (over: Partial<TestedModel> = {}): ModelTests => ({
  kits: [],
  tested: [
    { model: "ollama::qwen3.5:9b", kit: "writing", always: 5, sometimes: 0, jobs: 12, rounds: 1, stoppedEarly: false, medianSeconds: 40, tokensPerSecond: 20, testedAt: "2026-12-24T10:00:00Z", finished: true, outdated: false, missed: [], level: true, ...over },
  ],
});
const writing = (tests: ModelTests | null, key: string | null, name = "ollama::qwen3.5:9b") => scoresFor(publishedFor(name), tests, key).find((r) => r.id === "writing")!.score;

describe("published kit scores", () => {
  it("add up for every model", () => {
    for (const run of RUNS) {
      expect(Object.keys(run.kits).sort()).toEqual(KITS.map((k) => k.id).sort());
      for (const k of Object.values(run.kits)) expect(k.missed).toHaveLength(k.jobs - k.always);
    }
    expect(totals(publishedFor("qwen4:latest")!)).toEqual({ always: 47, jobs: 60 });
  });

  it("find the same weights under their other names", () => {
    for (const name of ["hf:unsloth/Qwen3.5-9B-GGUF", "bartowski/Qwen_Qwen3.5-9B-GGUF", "ollama::qwen3.5:9b", "engine::Qwen3.5-9B-Q4_K_M", "engine::Qwen3.5-9B-UD-Q4_K_XL"]) {
      expect(publishedFor(name)?.model, name).toBe("qwen3.5:9b");
    }
    for (const name of ["ollama::qwen4:latest", "qwen4", "hf:unsloth/Qwen4-35B-A3B-GGUF"]) expect(publishedFor(name)?.model, name).toBe("qwen4:latest");
    expect(publishedFor("hugging-quants/Llama-3.2-3B-Instruct-Q4_K_M-GGUF")?.model).toBe("llama3.2:3b");
  });

  it("never lend a score to another model", () => {
    for (const name of [
      "mradermacher/Huihui-Qwen3.5-9B-abliterated-GGUF",
      "mradermacher/Qwen3.5-9B-Kimi-k3-Distilled-GGUF",
      "Qwen/Qwen3.5-9B-Base",
      "AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF",
      "unsloth/Qwen4-Coder-30B-A3B-Instruct-GGUF",
      "bartowski/Llama-3.2-3B-Instruct-uncensored-GGUF",
      "ollama::qwen3.5:27b",
      "ollama::llama3.2:1b",
    ]) {
      expect(publishedFor(name), name).toBeNull();
    }
  });

  it("keeps a size or a version in the name", () => {
    expect(plainName("ollama::gemma4:12b")).toBe("gemma4-12b");
    expect(plainName("unsloth/DeepSeek-V4.1-Flash-GGUF")).toBe("deepseek-v4.1-flash");
  });
});

describe("whose score shows", () => {
  it("prefers this Mac's", () => {
    expect(writing(here(), "ollama::qwen3.5:9b")).toMatchObject({ always: 5, here: true });
  });
  it("uses ours when the model isn't here, or its test is out of date or unfinished", () => {
    expect(writing(here(), null)).toMatchObject({ always: 8, here: false });
    expect(writing(here({ outdated: true }), "ollama::qwen3.5:9b")).toMatchObject({ always: 8, here: false });
    expect(writing(here({ finished: false }), "ollama::qwen3.5:9b")).toMatchObject({ always: 8, here: false });
  });
  it("shows an old test when there is nothing else", () => {
    expect(writing(here({ model: "ollama::gemma4:12b", outdated: true }), "ollama::gemma4:12b", "ollama::gemma4:12b")).toMatchObject({ here: true, outdated: true });
  });
});
