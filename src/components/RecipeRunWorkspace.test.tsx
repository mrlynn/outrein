import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeRunWorkspace } from "./RecipeRunWorkspace";
import { SAMPLE_APPROVAL_VIEW, SAMPLE_INTENT_VIEW, SAMPLE_LEARN_VIEW, SAMPLE_RESUME_VIEW } from "../recipes/fixture";

describe("RecipeRunWorkspace", () => {
  it("centers a recipe with no work surface and keeps the Now card with the chat", () => {
    render(<RecipeRunWorkspace view={SAMPLE_LEARN_VIEW} chat={<div>Chat column</div>} />);
    expect(screen.queryByText("Poetry Studio")).toBeNull();
    expect(screen.getByText("Chat column")).toBeTruthy();
    expect(screen.getByText("Answer in your own words. A rough try is more useful than a perfect one.")).toBeTruthy();
    expect(screen.getByLabelText("Now")).toBeTruthy();
    expect(screen.getByLabelText("Aim, skipped. Review this stage")).toBeTruthy();
    expect(screen.getByLabelText("Map, skipped. Review this stage")).toBeTruthy();
    expect(screen.getByLabelText("Practice, current stage")).toBeTruthy();
  });

  it("lands on the Now card for the current stage", () => {
    render(<RecipeRunWorkspace view={SAMPLE_INTENT_VIEW} chat={<div>Chat</div>} />);
    expect(screen.getByRole("button", { name: "Rename Poem for a friend" })).toBeTruthy();
  });

  it("offers Delete from the run header menu", async () => {
    const user = userEvent.setup();
    const onDelete = vi.fn();
    render(<RecipeRunWorkspace view={SAMPLE_INTENT_VIEW} chat={<div>Chat</div>} onDelete={onDelete} />);
    await user.click(screen.getByRole("button", { name: "Actions for Poem for a friend" }));
    await user.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(onDelete).toHaveBeenCalled();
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
