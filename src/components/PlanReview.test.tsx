import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PlanReview } from "./PlanReview";
import type { PlanView } from "../api";

const plan: PlanView = { id: "p1", plan: "1. Read a.txt\n2. Write b.txt", status: "pending", round: 1 };

describe("PlanReview", () => {
  it("approves the plan as written", async () => {
    const onDecide = vi.fn();
    render(<PlanReview plan={plan} onDecide={onDecide} />);
    await userEvent.click(screen.getByRole("button", { name: "Approve" }));
    expect(onDecide).toHaveBeenCalledWith({ action: "approve", plan: plan.plan });
  });

  it("approves an edited plan", async () => {
    const onDecide = vi.fn();
    render(<PlanReview plan={plan} onDecide={onDecide} />);
    const box = screen.getByRole("textbox", { name: "Plan steps" });
    await userEvent.type(box, "\n3. Run the tests");
    await userEvent.click(screen.getByRole("button", { name: "Approve edited" }));
    expect(onDecide).toHaveBeenCalledWith({
      action: "approve",
      plan: "1. Read a.txt\n2. Write b.txt\n3. Run the tests",
    });
  });

  it("sends the plan back with feedback, or rejects it", async () => {
    const onDecide = vi.fn();
    render(<PlanReview plan={{ ...plan, round: 2 }} onDecide={onDecide} />);
    expect(screen.getByText("Revised plan (round 2)")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Revise…" }));
    const send = screen.getByRole("button", { name: "Send back" });
    expect((send as HTMLButtonElement).disabled).toBe(true);
    await userEvent.type(screen.getByRole("textbox", { name: "Revision feedback" }), "Add a test");
    await userEvent.click(send);
    expect(onDecide).toHaveBeenCalledWith({ action: "revise", feedback: "Add a test" });
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(onDecide).toHaveBeenLastCalledWith({ action: "reject" });
  });
});
