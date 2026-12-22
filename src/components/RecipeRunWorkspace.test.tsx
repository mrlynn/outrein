import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeRunWorkspace } from "./RecipeRunWorkspace";
import { SAMPLE_APPROVAL_VIEW, SAMPLE_INTENT_VIEW, SAMPLE_RESUME_VIEW } from "../recipes/fixture";

describe("RecipeRunWorkspace", () => {
  it("lands on the Now card for the current stage", () => {
    render(<RecipeRunWorkspace view={SAMPLE_INTENT_VIEW} chat={<div>Chat</div>} />);
    expect(screen.getByRole("button", { name: "Rename Poem for a friend" })).toBeTruthy();
    expect(screen.getByLabelText("Recipe stages")).toBeTruthy();
    expect(screen.getByText("Tell me who this poem is for, and the one thing you want them to keep.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Share the idea" })).toBeTruthy();
    expect(screen.getByText("It is for a friend")).toBeTruthy();
  });

  it("makes waiting approvals unmissable", async () => {
    const user = userEvent.setup();
    const onApproveAll = vi.fn();
    const onReviewEach = vi.fn();
    render(
      <RecipeRunWorkspace
        view={SAMPLE_APPROVAL_VIEW}
        chat={<div>Chat</div>}
        approveHint
        onApproveAll={onApproveAll}
        onReviewEach={onReviewEach}
      />,
    );
    expect(screen.getByText("Review these edits. Nothing changes until you approve.")).toBeTruthy();
    expect(screen.getByText("Edits wait on the cards. Use Approve all, or review each one.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Approve all" }));
    await user.click(screen.getByRole("button", { name: "Review each" }));
    expect(onApproveAll).toHaveBeenCalled();
    expect(onReviewEach).toHaveBeenCalled();
  });

  it("lets a done stage be reviewed, then returns to now", async () => {
    const user = userEvent.setup();
    const onReviewStage = vi.fn();
    const onReturn = vi.fn();
    const { rerender } = render(
      <RecipeRunWorkspace view={SAMPLE_RESUME_VIEW} chat={<div>Chat</div>} onReviewStage={onReviewStage} onReturn={onReturn} />,
    );
    expect(screen.getByText("Read the draft on the work surface. Say what to keep, and what still feels unfinished.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Intent, done. Review this stage" }));
    expect(onReviewStage).toHaveBeenCalledWith("intent");
    rerender(
      <RecipeRunWorkspace
        view={SAMPLE_RESUME_VIEW}
        chat={<div>Chat</div>}
        reviewingStageId="intent"
        onReviewStage={onReviewStage}
        onReturn={onReturn}
      />,
    );
    expect(screen.getByText("Looking back")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Return to now" }));
    expect(onReturn).toHaveBeenCalled();
  });
});
