import { describe, expect, it } from "vitest";
import type { TraceStep } from "./api";
import { formatMsShort, laneOf, visibleSteps } from "./runLanes";
import { landOf, levelAt, placeMarks, scaleOf, spansOf, stepAt, ticksOf, totals, type Mark } from "./runLand";
import { TRAIL_STEPS } from "./runs/trailFixture";

const step = (kind: string, atMs: number, durationMs: number | null, title = kind): TraceStep => ({ kind, title, body: "", atMs, durationMs });

describe("lanes", () => {
  it("shows every recorded kind except timing, and kinds it has never met", () => {
    for (const kind of ["git", "computer", "plan", "completion", "image_review", "something_new"]) expect(laneOf(kind)).not.toBeNull();
    expect(laneOf("timing")).toBeNull();
  });

  it("writes short durations", () => {
    expect([400, 9000, 90_000, 754_000, 3_600_000, 7_500_000].map(formatMsShort)).toEqual(["<1 s", "9 s", "1 min 30 s", "13 min", "1 h", "2 h 5 min"]);
  });
});

describe("time spent", () => {
  it("counts a delegate call as the subagent's time, once", () => {
    const spent = totals(spansOf([step("model", 1000, 1000), step("subagent", 5000, 4000), step("tool_result", 5010, 4010)]));
    expect(spent).toEqual([{ busy: "model", ms: 1000 }, { busy: "tool", ms: 10 }, { busy: "subagent", ms: 4000 }]);
  });

  it("counts a wait inside a subagent as waiting for you", () => {
    const sub = { ...step("subagent", 10_000, 8000), children: [step("permission", 5000, 3000)] };
    expect(totals(spansOf([sub]))).toEqual([{ busy: "subagent", ms: 5000 }, { busy: "you", ms: 3000 }]);
  });
});

describe("the land", () => {
  const land = landOf(TRAIL_STEPS);

  it("rises as the window fills and drops when older output is shortened", () => {
    expect(levelAt(land.knots, 75_000)).toBeGreaterThan(0.85);
    expect(levelAt(land.knots, 80_000)).toBeLessThan(0.5);
    expect(land.marks.filter((mark) => mark.label === "Older output shortened")).toHaveLength(1);
  });

  it("marks failures, repairs, waits and subagents, but not a clean finish", () => {
    const labels = land.marks.map((mark) => mark.label);
    expect(labels).toEqual(expect.arrayContaining(["Invalid JSON", "Allowed once, 9 s", "run_shell failed", "Self-check: kept the answer"]));
    expect(labels.some((label) => label.startsWith("Run"))).toBe(false);
    expect(land.branches).toHaveLength(1);
  });

  it("puts subagents that ran together on separate rows", () => {
    const child = [step("model", 100, 100)];
    const pair = landOf([{ ...step("subagent", 5000, 4000), children: child }, { ...step("subagent", 6000, 4000), children: child }, { ...step("subagent", 9000, 1000), children: child }]);
    expect(pair.branches.map((branch) => branch.row)).toEqual([0, 1, 0]);
  });

  it("draws a run with no timing or window use", () => {
    const bare = landOf([step("system", 0, null), step("model", 0, null)]);
    expect(bare.knots).toEqual([]);
    const scale = scaleOf(bare, 0, 100);
    expect(Number.isFinite(scale.x(0))).toBe(true);
    expect(landOf([]).end).toBeGreaterThan(landOf([]).start);
  });
});

describe("scale", () => {
  it("is even when no wait is long, and reads back", () => {
    const scale = scaleOf(landOf([step("model", 1000, 1000), step("tool_result", 2000, 1000)]), 0, 200);
    expect(scale.x(500)).toBeCloseTo(50);
    expect(scale.at(150)).toBeCloseTo(1500);
    expect(scale.cut).toHaveLength(0);
  });

  it("draws a two-hour wait short so the work stays readable", () => {
    const land = landOf([step("model", 10_000, 10_000), step("permission", 7_210_000, 7_200_000, "Allowed once"), step("model", 7_220_000, 10_000)]);
    const scale = scaleOf(land, 0, 900);
    expect(scale.cut).toHaveLength(1);
    expect(scale.x(10_000)).toBeCloseTo(360);
    expect(scale.x(7_210_000)).toBeCloseTo(540);
    expect(scale.at(scale.x(7_215_000))).toBeCloseTo(7_215_000);
    const ticks = ticksOf(land, scale, 900);
    expect(ticks.length).toBeGreaterThan(1);
    ticks.slice(1).forEach((tick, i) => expect(tick.x - ticks[i]!.x).toBeGreaterThanOrEqual(56));
  });
});

describe("labels and clicks", () => {
  it("keeps the important label when there is only room for one", () => {
    const mark = (cursor: number, rank: number): Mark => ({ cursor, rank, at: 10 + cursor, label: "A long enough label", tone: "repair", curl: false });
    const placed = placeMarks([mark(0, 3), mark(1, 0)], (at) => at, 200, 1);
    expect(placed.map((item) => item.text != null)).toEqual([false, true]);
  });

  it("never lets labels touch each other or another label's line", () => {
    const land = landOf(TRAIL_STEPS);
    const placed = placeMarks(land.marks, scaleOf(land, 0, 800).x, 800, 3).filter((item) => item.text);
    expect(placed.length).toBeGreaterThan(4);
    for (const a of placed) for (const b of placed) {
      if (b.text!.row > a.text!.row) expect(a.x < b.text!.x || a.x > b.text!.x + b.label.length * 6.7 + 14).toBe(true);
      if (a === b || a.text!.row !== b.text!.row || a.text!.x > b.text!.x) continue;
      expect(a.text!.x + a.label.length * 6.7 + 14).toBeLessThanOrEqual(b.text!.x + 0.01);
    }
  });

  it("picks the step under a click", () => {
    const at = stepAt(TRAIL_STEPS, 36_000);
    expect(visibleSteps(TRAIL_STEPS)[at]?.step.title).toBe("Allowed once");
  });
});
