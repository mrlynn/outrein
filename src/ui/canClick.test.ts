import { describe, expect, it } from "vitest";
import type { ProbeResult, ProbeSession } from "../api";
import { bestPointer, canClick, describeCanClick } from "./canClick";

const result = (model: string, probeId: string, passed: boolean, latencyMs: number, category = "computer_point"): ProbeResult => ({
  id: `${model}-${probeId}`,
  probeId,
  title: probeId,
  category,
  model,
  score: passed ? 1 : 0,
  passed,
  latencyMs,
  tokensPerSecond: null,
  output: "",
  detail: "",
  error: null,
  traceId: null,
  steps: [],
});

const session = (createdAt: string, results: ProbeResult[]): ProbeSession => ({ id: createdAt, title: "t", models: [], createdAt, results });

describe("canClick", () => {
  it("keeps the newest result per probe and picks the best pointer", () => {
    const scores = canClick([
      session("2026-12-01", [result("ollama::qwen3-vl:4b", "point.save", false, 900), result("ollama::gemma3:4b", "point.save", true, 3000)]),
      session("2026-12-02", [
        result("ollama::qwen3-vl:4b", "point.save", true, 800),
        result("ollama::qwen3-vl:4b", "point.icon", true, 1200),
        result("ollama::qwen3-vl:4b", "computer.bold", false, 100, "computer_tree"),
        result("ollama::gemma3:4b", "point.icon", false, 2000),
      ]),
    ]);
    const qwen = scores.get("ollama::qwen3-vl:4b")!;
    expect(qwen).toEqual({ model: "ollama::qwen3-vl:4b", hits: 2, tried: 2, medianMs: 1000 });
    expect(scores.get("ollama::gemma3:4b")?.hits).toBe(1);
    expect(bestPointer(scores)?.model).toBe("ollama::qwen3-vl:4b");
    expect(describeCanClick(qwen)).toBe("Can click 2/2 · 1.0 s");
  });

  it("has no best pointer without a hit", () => {
    expect(bestPointer(canClick([session("x", [result("m", "point.save", false, 10)])]))).toBeNull();
  });
});
