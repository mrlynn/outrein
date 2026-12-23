import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ProveView } from "./ProveView";
import type { ProveReport } from "../api";

const sample: ProveReport = {
  schema: 1,
  suite: "quick",
  repeats: 3,
  startedAt: "2026-12-23T10:00:00Z",
  finishedAt: "2026-12-23T10:20:00Z",
  cancelled: false,
  repro: {
    digest: "unknown",
    quantization: "unknown",
    harnessVariant: "prove",
    harnessOptions: null,
    packName: "unknown",
    packVersion: "unknown",
    probeName: "unknown",
    ollamaVersion: "unknown",
    chip: "Sample chip",
    memoryBytes: null,
    memoryLabel: "Sample memory",
    osVersion: "Sample OS",
  },
  models: [
    {
      model: "ollama::sample",
      skipped: null,
      verdict: "No clear difference",
      categories: [
        {
          category: "tool_calling",
          label: "Tool calling",
          baseline: [0.5, 0.5, 0.5],
          adaptive: [0.5, 0.6, 0.5],
          meanBaseline: 0.5,
          meanAdaptive: 0.53,
          spreadBaseline: 0,
          spreadAdaptive: 0.05,
          withinNoise: true,
          noise: "overlap",
          verdict: "No clear difference",
        },
      ],
      loopingBaseline: 0,
      loopingAdaptive: 0,
      repairsBaseline: 0,
      repairsAdaptive: 0,
      secondsBaseline: 1,
      secondsAdaptive: 1,
      tokensBaseline: 10,
      tokensAdaptive: 10,
      handoffsBaseline: 0,
      handoffsAdaptive: 0,
    },
  ],
  skipped: [],
  markdown: "SAMPLE",
};

describe("Before and after", () => {
  it("labels preview data as a sample and keeps the plain verdict", () => {
    render(
      <ProveView
        models={[]}
        fixture={{ step: "results", report: sample }}
      />,
    );
    expect(screen.getByText("Sample preview, not a real run")).toBeTruthy();
    expect(screen.getAllByText("No clear difference").length).toBeGreaterThan(0);
  });
});
