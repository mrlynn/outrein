import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ProbeResult, ProbeSession, ProbeSummary } from "../api";
import { bestFitSize, pickQuickProbes, sizeBytes, verdict } from "./checkLogic";

vi.mock("../api", async (orig) => {
  const real = await orig<typeof import("../api")>();
  return {
    ...real,
    api: {
      pullModel: vi.fn(async () => {}),
      listProbes: vi.fn(async () => PROBES),
      runProbes: vi.fn(async () => SESSION),
    },
  };
});

const PROBES: ProbeSummary[] = ["code.add", "code.sign", "tools.weather", "tools.add", "instruct.exact", "reason.product", "struct.person", "speed.count", "vision.color"].map(
  (id) => ({ id, title: id, category: id.split(".")[0], categoryLabel: id, blurb: "", source: "suite" }),
);

function result(model: string, probeId: string, category: string, passed: boolean, tps: number): ProbeResult {
  return { id: `${model}${probeId}`, probeId, title: probeId, category, model, score: passed ? 1 : 0, passed, latencyMs: 900, tokensPerSecond: tps, output: "", detail: "", error: null, traceId: null, steps: [] };
}

const NEW = "ollama::qwen4-coder:8b";
const MINE = "ollama::qwen3:8b";
const SESSION: ProbeSession = {
  id: "s1",
  title: "Quick check",
  models: [NEW, MINE],
  createdAt: "2026-12-16T12:00:00Z",
  results: [
    result(NEW, "code.add", "coding", true, 60),
    result(NEW, "code.sign", "coding", true, 60),
    result(NEW, "tools.add", "tool_calling", true, 60),
    result(MINE, "code.add", "coding", true, 40),
    result(MINE, "code.sign", "coding", false, 40),
    result(MINE, "tools.add", "tool_calling", true, 40),
  ],
};

const short = (k: string) => k.replace("ollama::", "");

describe("quick check logic", () => {
  it("picks the quick probes this install has", () => {
    expect(pickQuickProbes(PROBES)).toEqual(["code.add", "code.sign", "tools.weather", "tools.add", "instruct.exact", "reason.product", "struct.person", "speed.count"]);
    const other = [
      { ...PROBES[0], id: "x.code", category: "coding" },
      { ...PROBES[0], id: "x.tool", category: "tool_calling" },
      { ...PROBES[0], id: "x.vis", category: "vision" },
    ];
    expect(pickQuickProbes(other)).toEqual(["x.code", "x.tool"]);
  });

  it("chooses the largest size that sits in memory", () => {
    expect(Math.round(sizeBytes("8b")! / 1e9)).toBe(5);
    expect(bestFitSize(["8b", "30b", "235b"], 24)).toBe("30b");
    expect(bestFitSize(["8b", "30b"], 8)).toBe("8b");
    expect(bestFitSize(["70b"], 8)).toBe("70b");
    expect(bestFitSize(["e2b", "e4b"], null)).toBe("e2b");
    expect(bestFitSize([], 24)).toBeNull();
  });

  it("reads a session as the new model against yours", () => {
    const v = verdict(SESSION, NEW, MINE, short);
    expect(v.tallies.map((t) => [t.passed, t.total, t.tokensPerSecond])).toEqual([
      [3, 3, 60],
      [2, 3, 40],
    ]);
    expect(v.categories).toEqual([
      { category: "coding", scores: [{ passed: 2, total: 2 }, { passed: 1, total: 2 }] },
      { category: "tool_calling", scores: [{ passed: 1, total: 1 }, { passed: 1, total: 1 }] },
    ]);
    expect(v.headline).toBe("qwen4-coder:8b passed 3 of 3, ahead of qwen3:8b at 2. It is faster than qwen3:8b.");
    expect(verdict(SESSION, MINE, NEW, short).headline).toBe("qwen4-coder:8b still leads, 3 to 2 of 3. qwen3:8b is slower than qwen4-coder:8b.");
  });
});

describe("QuickCheck", () => {
  it("pulls, runs probes on both models and shows the verdict", async () => {
    const { QuickCheck } = await import("./QuickCheck");
    const { api } = await import("../api");
    const onCompare = vi.fn();
    render(<QuickCheck pullName="qwen4-coder:8b" yours={MINE} onCompareInChat={onCompare} onOpenBoard={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: /Pull and check qwen4-coder:8b/ }));
    await waitFor(() => expect(screen.getByText(/ahead of qwen3:8b/)).toBeTruthy());
    expect(api.pullModel).toHaveBeenCalledWith("qwen4-coder:8b", expect.any(Function));
    expect(api.runProbes).toHaveBeenCalledWith(pickQuickProbes(PROBES), [NEW, MINE], expect.any(Function));
    fireEvent.click(screen.getByRole("button", { name: "Try both in Compare" }));
    expect(onCompare).toHaveBeenCalledWith([MINE, NEW]);
  });

  it("can start again, without an error, after someone stops it", async () => {
    const { QuickCheck } = await import("./QuickCheck");
    const { api } = await import("../api");
    vi.mocked(api.runProbes).mockResolvedValueOnce(null);
    const onChecked = vi.fn();
    render(<QuickCheck pullName="qwen4-coder:8b" installed onChecked={onChecked} />);
    fireEvent.click(screen.getByRole("button", { name: "Run the quick check" }));
    await waitFor(() => expect(api.runProbes).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByRole("button", { name: "Run the quick check" })).toBeTruthy());
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onChecked).not.toHaveBeenCalled();
  });
});
