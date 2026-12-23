import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { RatchetRun } from "./RatchetRun";
import { RatchetLogbook, byDay } from "./RatchetLogbook";
import { ScoreRule } from "./ScoreRule";
import { HomeView } from "./HomeView";
import { CYCLE_FIX_KEPT, CYCLE_REJECTED, CYCLE_TUNE_KEPT, DIGEST, LOGBOOK, NIGHT_PLAN, OVERVIEW, RUN_IDLE, RUN_LOGS, LOGBOOK_RUNNING, RUN_NIGHTS, RUN_STATUS } from "../ratchet/fixture";
import { logNow, logText, took } from "../ratchet/log";
import { changeLine, dayRange, nightNotice, overviewLine, scoreLines } from "../ratchet/cycles";

describe("RatchetRun", () => {
  it("shows what a run is trying, and stops it", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_STATUS} />);
    expect(screen.getByText("Trying: Shorter tool descriptions for 9B models")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Run Now" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(screen.getAllByText("Stopping…").length).toBeGreaterThan(0);
  });

  it("shows the live log of a run, open from the start", () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_STATUS} logFixtures={RUN_LOGS} />);
    expect(screen.getByText("3 of 6 done")).toBeTruthy();
    expect(screen.getByText(/^Now:/).textContent).toBe("Now: Fix an async total · 48s");
    const log = screen.getByRole("log", { name: "Log" });
    expect(within(log).getByText(/step limit in 41s/)).toBeTruthy();
    expect(within(log).getByLabelText("Failed")).toBeTruthy();
    expect(within(log).getByLabelText("Running")).toBeTruthy();
  });

  it("opens the log of a finished cycle, and says when there is none", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_IDLE} logFixtures={RUN_LOGS} />);
    expect(screen.queryByRole("log")).toBeNull();
    const fix = screen.getByRole("article", { name: "Strip code fences around tool calls" });
    await userEvent.click(within(fix).getByRole("button", { name: "Show Log" }));
    expect(within(fix).getAllByText("cargo test prompt_tools")).toHaveLength(2);
    const old = screen.getByRole("article", { name: "Bench task 07 times out on qwen4" });
    await userEvent.click(within(old).getByRole("button", { name: "Show Log" }));
    expect(within(old).getByText(/^No log for this one/)).toBeTruthy();
  });

  it("merges a kept branch and applies a kept setting", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_IDLE} />);
    const review = screen.getByRole("region", { name: "Waiting for you" });
    expect(within(review).getAllByRole("article")).toHaveLength(2);
    const fix = within(review).getByRole("article", { name: "Strip code fences around tool calls" });
    expect(within(fix).getByRole("img", { name: "qwen3.5:9b: 41 of 60 runs passed before, 49 after" })).toBeTruthy();
    await userEvent.click(within(fix).getByRole("button", { name: "Merge Branch" }));
    expect(screen.getByRole("status").textContent).toBe("Merged outrein/ratchet-strip-code-fences into your checkout.");
    const tune = within(screen.getByRole("region", { name: "Waiting for you" })).getByRole("article");
    await userEvent.click(within(tune).getByRole("button", { name: "Apply" }));
    expect(screen.queryByRole("region", { name: "Waiting for you" })).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Applied to your settings.");
  });

  it("won't run before the charter is approved", () => {
    render(<RatchetRun projectId="p1" approved={false} fixture={{ ...RUN_IDLE, review: [], recent: [] }} />);
    expect((screen.getByRole("button", { name: "Run Now" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("points to the project a run is on when it isn't this one", async () => {
    let opened = "";
    render(<RatchetRun projectId="p2" approved fixture={{ ...RUN_IDLE, active: true, elsewhere: { id: "p1", name: "Outrein" } }} onOpenRatchet={(id) => (opened = id)} />);
    expect(screen.getByText("Ratchet is running on Outrein")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Run Now" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "See That Run" }));
    expect(opened).toBe("p1");
  });

  it("says why a run paused", () => {
    render(<RatchetRun projectId="p1" approved fixture={{ ...RUN_IDLE, paused: "5 changes are waiting for review." }} />);
    expect(screen.getByText("5 changes are waiting for review.")).toBeTruthy();
  });
});

describe("RatchetLogbook", () => {
  it("groups cycles by day with the numbers first", async () => {
    let opened = "";
    render(<RatchetLogbook entries={LOGBOOK} onOpenProject={(id) => (opened = id)} />);
    expect(screen.getAllByRole("article")).toHaveLength(4);
    expect(screen.getByText(/2 changes are waiting for you/)).toBeTruthy();
    expect(screen.getByText(/which is off limits \(bench\/\*\*\)/)).toBeTruthy();
    const waiting = screen.getByRole("region", { name: "Waiting for you" });
    expect(within(waiting).getAllByRole("article")).toHaveLength(2);
    expect(within(waiting).getByRole("img", { name: "qwen3.5:9b: 41 of 60 runs passed before, 49 after" })).toBeTruthy();
    await userEvent.click(within(waiting).getAllByRole("button", { name: "Review" })[0]);
    expect(opened).toBe("p1");
    expect(byDay(LOGBOOK).length).toBe(2);
  });

  it("says which project is running, with its live log open", async () => {
    let opened = "";
    render(<RatchetLogbook entries={LOGBOOK_RUNNING} logFixtures={RUN_LOGS} onOpenProject={(id) => (opened = id)} />);
    const now = screen.getByRole("region", { name: "Running now" });
    expect(within(now).getByText("Running now on Outrein")).toBeTruthy();
    expect(within(now).getByRole("log")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Open Reimann Explorer" }));
    expect(opened).toBe("pp1");
  });

  it("reads a real cycle's log from disk", async () => {
    const read = vi.spyOn(api, "ratchetLog").mockResolvedValue(RUN_LOGS.c3);
    render(<RatchetLogbook entries={LOGBOOK} />);
    await userEvent.click(screen.getAllByRole("button", { name: "Show Log" })[0]);
    expect(await screen.findByRole("log")).toBeTruthy();
    expect(read).toHaveBeenCalledWith("c3");
    read.mockRestore();
  });

  it("explains itself when empty", () => {
    render(<RatchetLogbook entries={[]} />);
    expect(screen.getByText("No cycles yet")).toBeTruthy();
  });
});

describe("ScoreRule", () => {
  const ticks = (el: HTMLElement) => el.querySelectorAll("line").length;
  it("draws a tick for every run and says when held-out tasks got worse", () => {
    const { container, rerender } = render(<ScoreRule rule={{ model: "qwen4", before: 41, after: 49, runs: 60 }} heldOut={false} />);
    expect(ticks(container)).toBe(60);
    expect(screen.getByText("+8")).toBeTruthy();
    expect(screen.getByText("Held-out tasks got worse.")).toBeTruthy();
    rerender(<ScoreRule rule={{ model: "qwen4", before: 200, after: 190, runs: 300 }} />);
    expect(ticks(container)).toBe(100);
    expect(screen.getByText("\u221210")).toBeTruthy();
    expect(screen.queryByText("Held-out tasks got worse.")).toBeNull();
  });
});

describe("log text", () => {
  it("says what is happening now and copies as text", () => {
    const lines = RUN_LOGS.c4;
    expect(logNow(lines)).toMatchObject({ stage: "Tier 1 of 2 · with the change · qwen3.5:9b", done: 3, total: 6 });
    expect(logNow([])).toEqual({ stage: "", step: null, done: 0, total: 0 });
    expect(logText(lines)).toMatch(/\[4\/6\] Fix an async total {2}…$/);
    const t = "2026-12-18T03:00:00Z";
    expect([took(t, "2026-12-18T03:00:09Z"), took(t, "2026-12-18T03:02:05Z"), took(t, "2026-12-18T04:04:00Z")]).toEqual(["9s", "2m 05s", "1h 04m"]);
  });
});

describe("cycle text", () => {
  it("reads scores, changes and the Home line", () => {
    expect(scoreLines(CYCLE_REJECTED)).toEqual([{ text: "qwen4 6/6 → 5/6", better: false, heldOut: null, rule: { model: "qwen4", before: 6, after: 5, runs: 6 } }]);
    expect(changeLine(CYCLE_FIX_KEPT)).toBe("2 files: prompt_tools.rs, llmjson.rs");
    expect(changeLine(CYCLE_TUNE_KEPT)).toBe("temperature → 0.2");
    expect(overviewLine(OVERVIEW)).toBe("Ran 3 cycles in the last day, 2 kept. 2 ready for review.");
    expect(overviewLine({ ...OVERVIEW, review: [], recent: 0 })).toBeNull();
    expect(overviewLine({ ...OVERVIEW, running: CYCLE_TUNE_KEPT, runningProject: "Outrein" })).toMatch(/^Trying “Fewer repairs/);
  });

  it("shows on Home under the Dream Journal", () => {
    render(<HomeView composer={null} dream={{ line: "A dream.", onOpen: () => {} }} ratchet={{ line: "2 ready for review.", onOpen: () => {} }} />);
    expect(screen.getByRole("button", { name: "Ratchet: 2 ready for review." })).toBeTruthy();
  });
});

describe("nights and digests", () => {
  it("turns nights on and off and shows the week", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_NIGHTS} nightFixture={{ ...NIGHT_PLAN, enabled: false }} digestFixture={DIGEST} />);
    expect(screen.getByText(/Sun–Thu from 02:00, up to 6 h, after Sleep, plugged in/)).toBeTruthy();
    const sw = screen.getByRole("switch", { name: "Run on its nights" }) as HTMLInputElement;
    expect(sw.checked).toBe(false);
    await userEvent.click(sw);
    expect(sw.checked).toBe(true);
    expect(screen.getByText(/Stuck on: Bench task 07 times out on qwen4/)).toBeTruthy();
    expect(screen.getByText(/Bench baseline: qwen3.5:9b 41\/60 → 46\/60/)).toBeTruthy();
  });

  it("marks a bench draft as added instead of applying it", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_NIGHTS} />);
    const draft = screen.getByRole("article", { name: /into a bench task/ });
    expect(within(draft).getByText(/2 files: task.json, README.md/)).toBeTruthy();
    await userEvent.click(within(draft).getByRole("button", { name: "Mark as Added" }));
    expect(screen.getByRole("status").textContent).toBe("Marked as added to the bench.");
  });

  it("names nights and says how a night went", () => {
    expect(dayRange([0, 1, 2, 3, 4])).toBe("Sun–Thu");
    expect(dayRange([5, 6])).toBe("Fri, Sat");
    expect(dayRange([0, 2])).toBe("Sun, Tue");
    expect(dayRange([0, 1, 2, 3, 4, 5, 6])).toBe("every night");
    expect(nightNotice({ project: "p1", night: true, cycles: 4, kept: 1 })).toEqual({ title: "Ratchet ran 4 cycles", body: "1 ready for your review." });
    expect(nightNotice({ project: "p1", night: false, cycles: 4 })).toBeNull();
  });
});
