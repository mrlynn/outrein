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
    expect(within(card).getByText(/2 of 3 pass\./)).toBeTruthy();
    const rows = within(card).getAllByRole("listitem");
    expect(rows).toHaveLength(3);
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
    expect(screen.getAllByLabelText("not run yet")).toHaveLength(3);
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
