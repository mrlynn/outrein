import { describe, expect, it } from "vitest";
import type { ModelEntry } from "../api";
import { MAX_VISION_CHECKS, rankVisionCandidates } from "./vision";

const entry = (name: string, backendId = "ollama", size = 1): ModelEntry =>
  ({ key: `${backendId}::${name}`, name, backendId, size }) as ModelEntry;

describe("rankVisionCandidates", () => {
  it("leaves out the current model and asks likely vision models on the same backend first", () => {
    const models = [
      entry("qwen3:8b", "ollama", 5),
      entry("llama3.1:8b", "ollama", 4),
      entry("gemma3:4b", "ollama", 3),
      entry("llava:7b", "lmstudio", 2),
      entry("llama3.2-vision:11b", "ollama", 7),
    ];
    const order = rankVisionCandidates(models, "ollama::qwen3:8b").map((m) => m.name);
    expect(order).toEqual(["gemma3:4b", "llama3.2-vision:11b", "llama3.1:8b", "llava:7b"]);
  });

  it("asks at most a fixed number of models", () => {
    const many = Array.from({ length: 60 }, (_, i) => entry(`m${i}`));
    expect(rankVisionCandidates(many, "ollama::m0")).toHaveLength(MAX_VISION_CHECKS);
  });
});
