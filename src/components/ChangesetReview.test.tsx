import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangesetView, GitInfo } from "../api";
import { ChangesetReview } from "./ChangesetReview";

afterEach(() => cleanup());
beforeEach(() => localStorage.clear());

const REVIEW: ChangesetView = {
  id: "cs1",
  conversationId: "c1",
  messageId: "m1",
  workspace: "/repo",
  source: "turn",
  status: "pending",
  additions: 1,
  deletions: 1,
  files: [
    {
      path: "a.txt",
      existed: true,
      status: "pending",
      binary: false,
      deleted: false,
      additions: 1,
      deletions: 1,
      unified: "@@ -1 +1 @@\n-one\n+ONE\n",
      hunks: [{ index: 0, header: "@@ -1 +1 @@", body: "-one\n+ONE\n", additions: 1, deletions: 1 }],
    },
  ] as ChangesetView["files"],
  verifyCommand: null,
  verifyOk: null,
  verifyOutput: null,
  feedback: null,
};

const GIT: GitInfo = { isRepo: true, root: "/repo", branch: "main", isWorktree: false, mainRoot: null, changed: 0 };

describe("Commit on apply", () => {
  it("commits the applied files with the chat title when the box is ticked", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(<ChangesetReview review={REVIEW} onDecide={onDecide} commitTitle="Uppercase one" git={GIT} />);
    const box = screen.getByRole("checkbox", { name: "Commit to main" });
    expect((box as HTMLInputElement).checked).toBe(false);
    await user.click(screen.getByRole("button", { name: "Apply all" }));
    expect(onDecide.mock.calls[0][0].commitMessage).toBeUndefined();

    await user.click(box);
    const message = screen.getByRole("textbox", { name: "Commit message" });
    expect((message as HTMLInputElement).value).toBe("Uppercase one");
    await user.clear(message);
    await user.type(message, "Shout the first word");
    await user.click(screen.getByRole("button", { name: "Apply all" }));
    expect(onDecide.mock.calls[1][0]).toEqual({
      files: [{ path: "a.txt", applyHunks: [0] }],
      commitMessage: "Shout the first word",
    });
    // The choice is remembered for the next review.
    expect(localStorage.getItem("oh.commitOnApply")).toBe("1");
  });

  it("offers no commit outside a repository and reports the result once applied", () => {
    const { rerender } = render(<ChangesetReview review={REVIEW} onDecide={() => {}} git={{ ...GIT, isRepo: false, branch: null }} />);
    expect(screen.queryByRole("checkbox", { name: /Commit/ })).toBeNull();
    rerender(<ChangesetReview review={{ ...REVIEW, status: "applied", commitSha: "abc1234" }} onDecide={() => {}} git={GIT} />);
    expect(screen.getByText("abc1234")).toBeTruthy();
    rerender(<ChangesetReview review={{ ...REVIEW, status: "applied", commitError: "nothing to commit" }} onDecide={() => {}} git={GIT} />);
    expect(screen.getByRole("alert").textContent).toContain("nothing to commit");
  });
});
