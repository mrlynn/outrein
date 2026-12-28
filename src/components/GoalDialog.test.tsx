import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { GoalDialog, buildOnly } from "./GoalDialog";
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
        choicesFixture={{
          choices: [
            { path: "/code/app", source: "chat", recommended: true },
            { path: "/Users/me/code/breakout", source: "allowed", recommended: false },
          ],
        }}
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

  it("starts on the recommended folder and offers to fix the project's folder", async () => {
    const onStart = vi.fn();
    const onProjectFolder = vi.fn();
    const byFolder = (folder: string) =>
      folder === "/Users/me/code/breakout"
        ? { isRepo: false, branch: null, folder, checks: ["npm run build"], setup: "npm ci", installed: true }
        : { isRepo: true, branch: "main", folder, checks: ["cargo test --manifest-path src-tauri/Cargo.toml && npm test"], setup: "npm ci" };
    render(
      <GoalDialog
        {...props}
        workspace="/Users/me/code/outrein"
        initialObjective="Runtime ReferenceError: LEVELS is not defined"
        onStart={onStart}
        onProjectFolder={onProjectFolder}
        suggestionsFixture={byFolder}
        choicesFixture={{
          choices: [
            { path: "/Users/me/code/outrein", source: "chat", recommended: false },
            { path: "/Users/me/code/breakout", source: "allowed", recommended: true, reason: "Its code mentions `LEVELS`." },
          ],
          projectId: "p1",
          projectName: "Breakout Game.",
          projectFolder: "/Users/me/code/outrein",
        }}
      />,
    );
    const check = screen.getByLabelText("Check command") as HTMLInputElement;
    await waitFor(() => expect(check.value).toBe("npm run build"));
    expect(screen.getByText(/Recommended: Its code mentions LEVELS/)).toBeTruthy();
    expect(screen.getByText(/A build or lint can pass with a runtime error/)).toBeTruthy();
    // Working in place on a folder with its packages installed needs no setup.
    expect((screen.getByLabelText("Setup command (optional)") as HTMLInputElement).value).toBe("");
    const fix = screen.getByRole("checkbox", { name: /Make ~\/code\/breakout the folder of the Breakout Game\. project/ }) as HTMLInputElement;
    expect(fix.checked).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onProjectFolder).toHaveBeenCalledWith("p1", "/Users/me/code/breakout");
    expect(onStart).toHaveBeenCalledWith(
      expect.objectContaining({ folder: "/Users/me/code/breakout", checkCommand: "npm run build", setupCommand: null, worktree: false }),
    );
  });

  it("starts from the original folder when the chat is still in an old goal's worktree", async () => {
    const onStart = vi.fn();
    const wt = "/Users/me/Library/Application Support/com.outrein.app/worktrees/outrein-goal-x";
    render(
      <GoalDialog
        {...props}
        workspace={wt}
        onStart={onStart}
        suggestionsFixture={GOAL_SUGGESTIONS}
        choicesFixture={{ choices: [{ path: "/Users/me/code/app", source: "chat", recommended: true }], leftWorktree: wt }}
      />,
    );
    expect(await screen.findByText(/still in an earlier goal's worktree/)).toBeTruthy();
    await waitFor(() => expect((screen.getByLabelText("Check command") as HTMLInputElement).value).toBe(GOAL_SUGGESTIONS.checks[0]));
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onStart).toHaveBeenCalledWith(expect.objectContaining({ folder: "/Users/me/code/app" }));
  });

  it("knows a build-only check from a test", () => {
    expect(buildOnly("npm run build")).toBe(true);
    expect(buildOnly("npm run lint && npm run build")).toBe(true);
    expect(buildOnly("tsc --noEmit")).toBe(true);
    expect(buildOnly("npm test")).toBe(false);
    expect(buildOnly("npm run build && npm test")).toBe(false);
    expect(buildOnly("cargo test")).toBe(false);
  });

  it("asks for a self-review unless it is turned off", async () => {
    const onStart = vi.fn();
    render(<GoalDialog {...props} onStart={onStart} suggestionsFixture={GOAL_SUGGESTIONS} />);
    await waitFor(() => expect((screen.getByRole("switch", { name: /Review its own change/ }) as HTMLInputElement).checked).toBe(true));
    await userEvent.click(screen.getByRole("switch", { name: /Review its own change/ }));
    await userEvent.click(screen.getByRole("button", { name: "Start Goal" }));
    expect(onStart).toHaveBeenCalledWith(expect.objectContaining({ selfReview: false }));
  });
});
