import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { GoalDialog } from "./GoalDialog";
import { GOAL_SUGGESTIONS } from "../goal/fixture";

const props = {
  open: true,
  workspace: "/code/app",
  initialObjective: "Fix the parser",
  modelLabel: "qwen3",
  onClose: () => {},
  onChooseWorkspace: () => {},
};

describe("GoalDialog", () => {
  it("fills the check and setup from the folder and starts the goal", async () => {
    const onStart = vi.fn();
    render(<GoalDialog {...props} onStart={onStart} suggestionsFixture={GOAL_SUGGESTIONS} />);
    const check = screen.getByLabelText("Check command") as HTMLInputElement;
    await waitFor(() => expect(check.value).toBe(GOAL_SUGGESTIONS.checks[0]));
    await userEvent.click(screen.getByRole("button", { name: "npm test" }));
    expect(check.value).toBe("npm test");
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onStart).toHaveBeenCalledWith(
      expect.objectContaining({
        objective: "Fix the parser",
        checkCommand: "npm test",
        setupCommand: "npm ci",
        maxTurns: 20,
        maxMinutes: 60,
        maxTokens: null,
        planFirst: true,
        allowAsk: false,
        worktree: true,
      }),
    );
  });

  it("works in place when the folder is not a repository", async () => {
    const onStart = vi.fn();
    render(
      <GoalDialog
        {...props}
        onStart={onStart}
        suggestionsFixture={{ isRepo: false, branch: null, checks: ["pytest -q"], setup: null }}
      />,
    );
    expect(await screen.findByText(/app is not a git repository/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onStart).toHaveBeenCalledWith(expect.objectContaining({ worktree: false, checkCommand: "pytest -q" }));
  });

  it("needs a folder, a check and a sane budget", async () => {
    const onStart = vi.fn();
    const { rerender } = render(<GoalDialog {...props} workspace={null} onStart={onStart} />);
    expect(screen.getByRole("button", { name: "Choose Folder…" })).toBeTruthy();
    expect((screen.getByRole("button", { name: "Start Goal" }) as HTMLButtonElement).disabled).toBe(true);
    rerender(<GoalDialog {...props} onStart={onStart} suggestionsFixture={GOAL_SUGGESTIONS} />);
    const turns = screen.getByLabelText("Turns");
    await userEvent.clear(turns);
    await userEvent.type(turns, "0");
    expect((screen.getByRole("button", { name: "Start Goal" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("works on another folder the chat may use, with that folder's own checks", async () => {
    const onStart = vi.fn();
    const byFolder = (folder: string) =>
      folder === "/Users/me/code/breakout"
        ? { isRepo: false, branch: null, folder, checks: ["npm run lint", "npm run build"], setup: "npm ci" }
        : GOAL_SUGGESTIONS;
    render(
      <GoalDialog
        {...props}
        onStart={onStart}
        suggestionsFixture={byFolder}
        foldersFixture={[{ path: "/Users/me/code/breakout", display: "~/code/breakout", scope: "always", exists: true }]}
      />,
    );
    const check = screen.getByLabelText("Check command") as HTMLInputElement;
    await waitFor(() => expect(check.value).toBe(GOAL_SUGGESTIONS.checks[0]));
    await userEvent.click(await screen.findByRole("button", { name: "~/code/breakout" }));
    // The other folder's checks replace the first folder's, never mix with them.
    await waitFor(() => expect(check.value).toBe("npm run lint"));
    expect(screen.queryByRole("button", { name: "npm test" })).toBeNull();
    expect(screen.getByText(/The chat moves to ~\/code\/breakout/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onStart).toHaveBeenCalledWith(
      expect.objectContaining({ folder: "/Users/me/code/breakout", checkCommand: "npm run lint", worktree: false }),
    );
  });

  it("says when the folder has no test or build script", async () => {
    render(
      <GoalDialog
        {...props}
        onStart={() => {}}
        suggestionsFixture={{ isRepo: false, branch: null, checks: [], setup: null }}
      />,
    );
    expect(await screen.findByText(/No test or build script found in \/code\/app/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Start Goal" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
