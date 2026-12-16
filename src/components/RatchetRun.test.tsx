import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { RatchetRun } from "./RatchetRun";
import { RatchetLogbook, byDay } from "./RatchetLogbook";
import { HomeView } from "./HomeView";
import { CYCLE_FIX_KEPT, CYCLE_REJECTED, CYCLE_TUNE_KEPT, LOGBOOK, OVERVIEW, RUN_IDLE, RUN_STATUS } from "../ratchet/fixture";
import { changeLine, overviewLine, scoreLines } from "../ratchet/cycles";

describe("RatchetRun", () => {
  it("shows what a run is trying, and stops it", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_STATUS} />);
    expect(screen.getByText("Trying: Shorter tool descriptions for 9B models")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Run Now" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(screen.getAllByText("Stopping…").length).toBeGreaterThan(0);
  });

  it("merges a kept branch and applies a kept setting", async () => {
    render(<RatchetRun projectId="p1" approved fixture={RUN_IDLE} />);
    const review = screen.getByRole("region", { name: "Waiting for you" });
    expect(within(review).getAllByRole("article")).toHaveLength(2);
    const fix = within(review).getByRole("article", { name: "Strip code fences around tool calls" });
    expect(within(fix).getByText("qwen3.5:9b 41/60 → 49/60")).toBeTruthy();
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

  it("says why a run paused", () => {
    render(<RatchetRun projectId="p1" approved fixture={{ ...RUN_IDLE, paused: "5 changes are waiting for review." }} />);
    expect(screen.getByText("5 changes are waiting for review.")).toBeTruthy();
  });
});

describe("RatchetLogbook", () => {
  it("groups cycles by day with the numbers first", async () => {
    let opened = "";
    render(<RatchetLogbook fixture={LOGBOOK} onOpenProject={(id) => (opened = id)} />);
    expect(screen.getAllByRole("article")).toHaveLength(4);
    expect(screen.getByText(/2 changes waiting for your review/)).toBeTruthy();
    expect(screen.getByText(/which is off limits \(bench\/\*\*\)/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Review in Outrein" }));
    expect(opened).toBe("p1");
    expect(byDay(LOGBOOK).length).toBe(2);
  });

  it("explains itself when empty", () => {
    render(<RatchetLogbook fixture={[]} />);
    expect(screen.getByText("No cycles yet")).toBeTruthy();
  });
});

describe("cycle text", () => {
  it("reads scores, changes and the Home line", () => {
    expect(scoreLines(CYCLE_REJECTED)).toEqual([{ text: "qwen4 6/6 → 5/6", better: false, heldOut: null }]);
    expect(changeLine(CYCLE_FIX_KEPT)).toBe("2 files: prompt_tools.rs, llmjson.rs");
    expect(changeLine(CYCLE_TUNE_KEPT)).toBe("temperature → 0.2");
    expect(overviewLine(OVERVIEW)).toBe("Ran 3 cycles in the last day, 2 kept. 2 ready for review.");
    expect(overviewLine({ ...OVERVIEW, review: [], recent: 0 })).toBeNull();
    expect(overviewLine({ ...OVERVIEW, running: CYCLE_TUNE_KEPT, runningProject: "Outrein" })).toMatch(/^Trying “Fewer repairs/);
  });

  it("shows on Home under the Dream Journal", () => {
    render(<HomeView composer={null} dream={{ line: "A dream.", onOpen: () => {} }} ratchet={{ line: "2 ready for review.", onOpen: () => {} }} />);
    expect(screen.getByRole("button", { name: "Self-improvement: 2 ready for review." })).toBeTruthy();
  });
});
