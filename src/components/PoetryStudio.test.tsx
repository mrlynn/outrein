import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PoetryStudio } from "./PoetryStudio";
import { SAMPLE_APPROVAL_VIEW, SAMPLE_RUN_VIEW } from "../recipes/fixture";

describe("PoetryStudio", () => {
  it("shows the meter strip and can open the story map", async () => {
    const user = userEvent.setup();
    render(<PoetryStudio view={SAMPLE_RUN_VIEW} initialTab="draft" />);
    expect(screen.getByText("Poetry Studio")).toBeTruthy();
    expect(screen.getAllByText(/The morning light across the bay/).length).toBeGreaterThan(0);
    expect(screen.getAllByLabelText("On. This line sits on the beat.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Off").length).toBeGreaterThan(0);
    expect(screen.getByText("This line runs short for the form.")).toBeTruthy();
    expect(screen.getByText("The line endings do not follow the rhyme scheme.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Story Map" }));
    expect(screen.getByText("Movements")).toBeTruthy();
    expect(screen.getByText("Threads")).toBeTruthy();
  });

  it("approves a waiting arc edit", async () => {
    const user = userEvent.setup();
    const onApprove = vi.fn();
    render(<PoetryStudio view={SAMPLE_APPROVAL_VIEW} onApprove={onApprove} initialTab="arc" />);
    await user.click(screen.getAllByRole("button", { name: "Approve" })[0]);
    expect(onApprove).toHaveBeenCalled();
  });

  it("opens the Arc tab when Review each asks for it", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<PoetryStudio view={SAMPLE_APPROVAL_VIEW} initialTab="draft" tabNonce={0} />);
    expect(screen.getAllByText(/The morning light across the bay/).length).toBeGreaterThan(0);
    rerender(<PoetryStudio view={SAMPLE_APPROVAL_VIEW} initialTab="arc" tabNonce={1} />);
    expect(screen.getByText("Open on the object, so the feeling arrives later.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Draft" }));
    expect(screen.queryByText("Open on the object, so the feeling arrives later.")).toBeNull();
    rerender(<PoetryStudio view={SAMPLE_APPROVAL_VIEW} initialTab="arc" tabNonce={2} />);
    expect(screen.getByText("Open on the object, so the feeling arrives later.")).toBeTruthy();
  });
});
