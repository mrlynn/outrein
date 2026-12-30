import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { formatDuration, formatTokens, GoalPanel, goalStatusLabel, goalTitle } from "./GoalPanel";
import { GOAL_PASSED, GOAL_REVIEWED, GOAL_RUNNING } from "../goal/fixture";

const handlers = () => ({
  onStop: vi.fn(),
  onContinue: vi.fn(),
  onDiff: vi.fn(async () => ({ stat: " a.txt | 2 +-", patch: "diff --git a/a.txt b/a.txt\n-old\n+new", truncated: false })),
  onMerge: vi.fn(),
  onDiscard: vi.fn(),
  onOpenTrace: vi.fn(),
});

describe("GoalPanel", () => {
  it("shows a running goal's turn, budget and progress log, and stops it", async () => {
    const h = handlers();
    render(<GoalPanel goal={GOAL_RUNNING} {...h} />);
    expect(screen.getByText("Turn 3: working")).toBeTruthy();
    expect(screen.getByText(/Turn 3 of 20 · 9m 12s · 31k tokens/)).toBeTruthy();
    expect(screen.getByText("Baseline")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Merge/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(h.onStop).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Open turn 2 in Runs" }));
    expect(h.onOpenTrace).toHaveBeenCalledWith("trace-goal-2");
  });

  it("expands a turn to show the check output", async () => {
    render(<GoalPanel goal={GOAL_RUNNING} {...handlers()} />);
    await userEvent.click(screen.getByText("Turn 2"));
    expect(screen.getByText(/Check exit 1 after 48s/)).toBeTruthy();
    expect(screen.getByText(/parses compact JSON/)).toBeTruthy();
  });

  it("offers review, merge and a two-step discard once the check passes", async () => {
    const h = handlers();
    render(<GoalPanel goal={GOAL_PASSED} {...h} />);
    expect(screen.getByText("Check passed")).toBeTruthy();
    expect(screen.getByText("The check passed after 3 turns.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Merge into main" }));
    expect(h.onMerge).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(h.onDiscard).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete Branch" }));
    expect(h.onDiscard).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Review Changes" }));
    expect(await screen.findByText("Changes on the goal's branch")).toBeTruthy();
    expect(screen.getByText("+new")).toBeTruthy();
  });

  it("says beside the buttons why a merge was refused, and clears it on the next try", async () => {
    const h = handlers();
    h.onMerge.mockRejectedValueOnce(new Error("Couldn't merge the goal's branch: it has uncommitted changes in a.txt."));
    render(<GoalPanel goal={GOAL_PASSED} {...h} />);
    const merge = screen.getByRole("button", { name: "Merge into main" }) as HTMLButtonElement;
    await userEvent.click(merge);
    const panel = within(screen.getByRole("region", { name: "Goal" }));
    expect((await panel.findByRole("alert")).textContent).toContain("uncommitted changes in a.txt");
    expect(merge.disabled).toBe(false);
    await userEvent.click(merge);
    expect(h.onMerge).toHaveBeenCalledTimes(2);
    expect(panel.queryByRole("alert")).toBeNull();
  });

  it("lets a stuck goal continue", async () => {
    const h = handlers();
    render(<GoalPanel goal={{ ...GOAL_RUNNING, status: "stuck", phase: undefined, reason: "3 turns in a row changed nothing." }} {...h} />);
    expect(screen.getByText("Stuck")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(h.onContinue).toHaveBeenCalled();
  });

  it("formats time and tokens compactly", () => {
    expect(formatDuration(42)).toBe("42s");
    expect(formatDuration(600)).toBe("10m");
    expect(formatDuration(3720)).toBe("1h 2m");
    expect(formatTokens(950)).toBe("950");
    expect(formatTokens(1234)).toBe("1.2k");
    expect(formatTokens(2_500_000)).toBe("2.5M");
    expect(goalStatusLabel({ ...GOAL_RUNNING, phase: "checking" })).toBe("Turn 3: running the check");
  });
});

describe("goalTitle", () => {
  it("names a pasted error report by its message, not its headings", () => {
    const pasted =
      "## Error Type\nRuntime ReferenceError\n\n## Error Message\nLEVELS is not defined\n\n    at launchBall (lib/game.js:76:17)";
    expect(goalTitle(pasted)).toBe("Runtime ReferenceError: LEVELS is not defined");
    expect(goalTitle("Make the tests pass")).toBe("Make the tests pass");
    const long = goalTitle(
      "Refactor the importer so that every CSV dialect we have seen in the wild parses cleanly and quickly",
    );
    expect(long.endsWith("…")).toBe(true);
    expect(long).not.toContain("quickly");
  });
});

describe("GoalPanel setup output", () => {
  it("keeps a failed setup's log behind Show output", async () => {
    const failed = {
      ...GOAL_RUNNING,
      status: "failed" as const,
      reason: "The setup command `npm ci` failed (exit 255). It was not allowed to write `~/.npm/_cacache`.",
      setupOutput: "npm error code EPERM\nnpm error path /Users/me/.npm/_cacache",
    };
    render(
      <GoalPanel
        goal={failed}
        onStop={() => {}}
        onContinue={() => {}}
        onDiff={async () => ({ stat: "", patch: "", truncated: false })}
        onMerge={() => {}}
        onDiscard={() => {}}
        onOpenTrace={() => {}}
      />,
    );
    expect(screen.queryByText(/npm error code EPERM/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Show output" }));
    expect(screen.getByText(/npm error code EPERM/)).toBeTruthy();
  });

  it("names the turn in which the goal reviewed its own change", () => {
    const h = handlers();
    render(<GoalPanel goal={GOAL_REVIEWED} {...h} />);
    expect(screen.getByText("Review")).toBeTruthy();
    expect(screen.queryByText("Turn 4")).toBeNull();
    expect(goalStatusLabel({ ...GOAL_RUNNING, phase: "reviewing" })).toContain("reviewing its change");
  });
});
