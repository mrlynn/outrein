import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ProjectBaseline } from "./ProjectBaseline";
import { ProjectRatchet } from "./ProjectRatchet";
import { MEASUREMENT, RATCHET_APPROVED, RATCHET_PROJECT } from "../ratchet/fixture";

const charter = RATCHET_PROJECT.charter!;

describe("ProjectBaseline", () => {
  it("shows each command's result, its number, and why one failed", async () => {
    render(<ProjectBaseline projectId="pp1" charter={charter} fixture={MEASUREMENT} />);
    const card = screen.getByRole("region", { name: "Where it stands" });
    expect(within(card).getByText(/4 of 5 pass\./)).toBeTruthy();
    const rows = within(card).getAllByRole("listitem");
    expect(rows).toHaveLength(5);
    expect(within(rows[3]).getByLabelText("Reads 112").getAttribute("title")).toBe("Middle of 3 runs: 112, 112.4, 111.8");
    expect(within(rows[4]).getByText("held out")).toBeTruthy();
    expect(within(rows[0]).getByLabelText("Reads 41")).toBeTruthy();
    expect(within(rows[0]).getByText("primary")).toBeTruthy();
    expect(within(rows[1]).getByLabelText("failed")).toBeTruthy();
    await userEvent.click(within(rows[1]).getByRole("button", { name: "Why" }));
    expect(within(rows[1]).getByText(/Found 2 errors in 2 files/)).toBeTruthy();
    expect(within(card).getByText(/Each failing command is now in the backlog/)).toBeTruthy();
  });

  it("invites a first measurement", () => {
    render(<ProjectBaseline projectId="pp1" charter={charter} fixture={null} />);
    expect(screen.getByRole("button", { name: "Measure Now" })).toBeTruthy();
    expect(screen.getAllByLabelText("not run yet")).toHaveLength(5);
  });
});

describe("ProjectRatchet for your own project", () => {
  it("shows the commands, Where It Stands, and runs judged by the commands", () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={RATCHET_PROJECT} measurementFixture={MEASUREMENT} />);
    expect(screen.getByText("Measured by")).toBeTruthy();
    expect(screen.getAllByText("npx tsc --noEmit")).toHaveLength(2);
    expect(screen.getByRole("region", { name: "Where it stands" })).toBeTruthy();
    expect(screen.getByText(/runs your commands on the change and on main/)).toBeTruthy();
  });

  it("keeps bench runs for an Outrein checkout", () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={RATCHET_APPROVED} />);
    expect(screen.queryByRole("region", { name: "Where it stands" })).toBeNull();
    expect(screen.getByRole("region", { name: "Ratchet runs" })).toBeTruthy();
  });
});

describe("Tests and perf lanes", () => {
  it("shows a kept change's commands before and after, and a run inside the noise", async () => {
    const { CommandTable } = await import("./RatchetLogbook");
    const { CYCLE_PROJECT_TESTS, CYCLE_PROJECT_PERF } = await import("../ratchet/fixture");
    const { commandDeltas } = await import("../ratchet/cycles");
    const { unmount } = render(<CommandTable deltas={commandDeltas(CYCLE_PROJECT_TESTS)} />);
    const table = screen.getByRole("table", { name: "Before and after" });
    const tests = within(table).getByText("Unit tests").closest("tr")!;
    expect(within(tests).getByText("41")).toBeTruthy();
    expect(within(tests).getByText("47")).toBeTruthy();
    expect(within(tests).getByText("better")).toBeTruthy();
    unmount();
    render(<CommandTable deltas={commandDeltas(CYCLE_PROJECT_PERF)} />);
    const size = screen.getByText("First load JS (kB)").closest("tr")!;
    expect(within(size).getByText("111.6 (3 runs)")).toBeTruthy();
    expect(within(size).getByText("within the noise")).toBeTruthy();
  });

  it("offers Suggest Ideas and asks which number a tests idea moves", async () => {
    const { ProjectBacklog } = await import("./ProjectBacklog");
    const { BACKLOG_PROJECT, CHARTER_MENU } = await import("../ratchet/fixture");
    render(<ProjectBacklog projectId="pp1" lanes={charter.lanes} menu={CHARTER_MENU} commands={charter.commands} fixture={BACKLOG_PROJECT} />);
    expect(screen.getByRole("button", { name: "Suggest Ideas" })).toBeTruthy();
    expect(screen.getAllByText("Suggested").length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Add Idea…" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Lane" }));
    expect(screen.queryByRole("option", { name: /^tune/ })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /^tool/ })).toBeNull();
    await userEvent.click(screen.getByRole("option", { name: /^tests/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Number to move" }));
    const options = screen.getAllByRole("option").map((o) => o.textContent);
    expect(options).toEqual(["Unit tests (higher is better)", "First load JS (kB) (lower is better)"]);
  });
});
