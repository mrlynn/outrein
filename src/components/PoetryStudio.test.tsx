import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PoetryStudio } from "./PoetryStudio";
import { SAMPLE_RUN_VIEW } from "../recipes/fixture";

describe("PoetryStudio", () => {
  it("shows the meter strip and can open the story map", async () => {
    const user = userEvent.setup();
    render(<PoetryStudio view={SAMPLE_RUN_VIEW} initialTab="draft" />);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(screen.getAllByText(/The morning light across the bay/).length).toBeGreaterThan(0);
    expect(screen.getAllByLabelText("This line sits on the beat.").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Story Map" }));
    expect(screen.getByText("Movements")).toBeTruthy();
    expect(screen.getByText("Threads")).toBeTruthy();
  });

  it("approves a waiting arc edit", async () => {
    const user = userEvent.setup();
    const onApprove = vi.fn();
    render(<PoetryStudio view={SAMPLE_RUN_VIEW} onApprove={onApprove} initialTab="arc" />);
    await user.click(screen.getByRole("button", { name: "Approve" }));
    expect(onApprove).toHaveBeenCalled();
  });
});
