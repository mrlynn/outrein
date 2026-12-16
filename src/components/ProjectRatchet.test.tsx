import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ProjectRatchet } from "./ProjectRatchet";
import { RATCHET_DRAFT, RATCHET_INTERVIEW } from "../ratchet/fixture";
import type { Ratchet } from "../api";

describe("ProjectRatchet", () => {
  it("starts with the goal in your words", async () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={null} />);
    const start = screen.getByRole("button", { name: "Hone the Goal" });
    expect((start as HTMLButtonElement).disabled).toBe(true);
    await userEvent.type(screen.getByLabelText("What should it keep improving?"), "Finish more coding tasks");
    await userEvent.click(start);
    expect(screen.getByText("Question 1 of 5")).toBeTruthy();
    expect(screen.getByText("“Finish more coding tasks”")).toBeTruthy();
  });

  it("asks the first open question and fills an answer from a suggestion", async () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={RATCHET_INTERVIEW} />);
    expect(screen.getByText("Question 3 of 5")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "What must never get worse?" })).toBeTruthy();
    const next = screen.getByRole("button", { name: "Next" });
    expect((next as HTMLButtonElement).disabled).toBe(true);
    const list = screen.getByRole("list", { name: "Suggested answers" });
    await userEvent.click(within(list).getByText("Sleep's safety checks."));
    expect((screen.getByLabelText("What must never get worse?") as HTMLTextAreaElement).value).toBe("Sleep's safety checks.");
    await userEvent.click(next);
    expect(screen.getByText("Question 4 of 5")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Back" }));
    expect((screen.getByLabelText("What must never get worse?") as HTMLTextAreaElement).value).toBe("Sleep's safety checks.");
  });

  it("shows the draft with its notes and approves it", async () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={RATCHET_DRAFT} />);
    expect(screen.getByText("Draft · v1")).toBeTruthy();
    expect(screen.getByText(/finishes more everyday coding tasks/)).toBeTruthy();
    expect(screen.getByText(/Worth a look:/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Approve Charter" }));
    expect(screen.getByText("Approved · v1")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Approve Charter" })).toBeNull();
  });

  it("won't approve while something blocks it", () => {
    const blocked: Ratchet = { ...RATCHET_DRAFT, flags: [{ level: "error", text: "Add at least one gate." }] };
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={blocked} />);
    expect((screen.getByRole("button", { name: "Approve Charter" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Fix first:/)).toBeTruthy();
  });

  it("edits the charter, which needs approving again", async () => {
    render(<ProjectRatchet projectId="pp1" model={null} models={[]} fixture={{ ...RATCHET_DRAFT, state: "approved", approvedVersion: 1 }} />);
    expect(screen.getByText("Approved · v1")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Edit…" }));
    const dialog = screen.getByRole("dialog", { name: "Edit the Charter" });
    const mission = within(dialog).getByLabelText("Mission");
    await userEvent.clear(mission);
    await userEvent.type(mission, "Pass 17 of 20 bench tasks with qwen4.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(screen.getByText("Pass 17 of 20 bench tasks with qwen4.")).toBeTruthy();
    expect(screen.getByText("Draft · v2")).toBeTruthy();
  });
});
