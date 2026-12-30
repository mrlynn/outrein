import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ToolCall } from "../api";

const addCommandRule = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, addCommandRule: (...args: unknown[]) => addCommandRule(...args) } };
});

const { ToolCallCard } = await import("./ToolCallCard");

const CALL: ToolCall = { id: "c1", name: "run_shell", arguments: { command: "npm test -- --watch" } };

describe("Approval card focus", () => {
  function Chat({ asking, onDecide }: { asking: boolean; onDecide: (d: string) => void }) {
    return (
      <>
        <textarea aria-label="Message" />
        <ToolCallCard call={CALL} result={undefined} awaitingApproval={asking} running onDecide={onDecide} />
      </>
    );
  }

  it("never lets typing answer a card that arrives meanwhile", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    const { rerender } = render(<Chat asking={false} onDecide={onDecide} />);
    const field = screen.getByRole("textbox", { name: "Message" });
    await user.type(field, "also");
    rerender(<Chat asking onDecide={onDecide} />);
    await user.keyboard(" check{Enter}this");
    expect(onDecide).not.toHaveBeenCalled();
    expect(field).toHaveProperty("value", "also check\nthis");
    // The card says it is waiting, and doesn't promise that Return allows.
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.queryByText(/Return to allow/)).toBeNull();
    // Moving to the button makes the keys work again.
    act(() => screen.getByRole("button", { name: "Allow once" }).focus());
    expect(screen.getByText(/Return to allow/)).toBeTruthy();
    await user.keyboard("{Enter}");
    expect(onDecide).toHaveBeenCalledExactlyOnceWith("approve");
  });

  it("takes the focus when nobody is typing", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    const { rerender } = render(<Chat asking={false} onDecide={onDecide} />);
    rerender(<Chat asking onDecide={onDecide} />);
    await user.keyboard("{Enter}");
    expect(onDecide).toHaveBeenCalledExactlyOnceWith("approve");
  });
});

describe("Approval card rules", () => {
  beforeEach(() => {
    addCommandRule.mockReset();
    addCommandRule.mockResolvedValue({ id: "r1", pattern: "npm test *", action: "allow", createdAt: "" });
  });

  it("saves an allow rule from the suggested pattern and approves the call", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(
      <ToolCallCard
        call={CALL}
        result={undefined}
        awaitingApproval
        approvalHint={{ suggestedPattern: "npm test *" }}
        running
        onDecide={onDecide}
      />,
    );
    await user.click(screen.getByRole("button", { name: /save a rule/i }));
    expect(screen.getByRole("textbox", { name: "Command pattern" })).toHaveProperty("value", "npm test *");
    await user.click(screen.getByRole("button", { name: "Always allow matching" }));
    expect(addCommandRule).toHaveBeenCalledWith("npm test *", "allow");
    expect(onDecide).toHaveBeenCalledWith("approve");
  });

  it("saves a deny rule and denies the call", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(
      <ToolCallCard call={CALL} result={undefined} awaitingApproval approvalHint={{ suggestedPattern: "npm test *" }} running onDecide={onDecide} />,
    );
    await user.click(screen.getByRole("button", { name: /save a rule/i }));
    const field = screen.getByRole("textbox", { name: "Command pattern" });
    await user.clear(field);
    await user.type(field, "npm *");
    await user.click(screen.getByRole("button", { name: "Always deny matching" }));
    expect(addCommandRule).toHaveBeenCalledWith("npm *", "deny");
    expect(onDecide).toHaveBeenCalledWith("deny");
  });

  it("names the ask rule that paused the command, and hides the rule row for other tools", () => {
    const { rerender } = render(
      <ToolCallCard call={CALL} result={undefined} awaitingApproval approvalHint={{ suggestedPattern: "npm test *", rule: "npm*" }} running onDecide={vi.fn()} />,
    );
    expect(screen.getByText("npm*")).toBeTruthy();
    rerender(
      <ToolCallCard call={{ id: "c2", name: "write_file", arguments: { path: "a" } }} result={undefined} awaitingApproval running onDecide={vi.fn()} />,
    );
    expect(screen.queryByRole("button", { name: /save a rule/i })).toBeNull();
  });
});

describe("Folder ask", () => {
  const MKDIR: ToolCall = { id: "c3", name: "run_shell", arguments: { command: "mkdir -p ~/code/breakout" } };
  const folder = { path: "/Users/me/code/breakout", paths: ["/Users/me/code/breakout"], display: "~/code/breakout", reason: "write" as const };

  it("offers once, this chat, always and deny, with this chat as the default", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(<ToolCallCard call={MKDIR} result={undefined} awaitingApproval approvalHint={{ folder }} running model="qwen4" onDecide={onDecide} />);
    expect(screen.getByText("qwen4 wants to write in ~/code/breakout")).toBeTruthy();
    expect(screen.getByText(/sandbox stopped this command/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /save a rule/i })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Allow for this chat" }));
    await user.click(screen.getByRole("button", { name: "Always allow" }));
    expect(onDecide).toHaveBeenLastCalledWith("alwaysFolder");
    await user.click(screen.getByRole("button", { name: "Allow once" }));
    expect(onDecide).toHaveBeenLastCalledWith("approve");
    await user.click(screen.getByRole("button", { name: "Allow for this chat" }));
    expect(onDecide).toHaveBeenLastCalledWith("allowFolder");
    await user.click(screen.getByRole("button", { name: "Deny" }));
    expect(onDecide).toHaveBeenLastCalledWith("deny");
  });
});

describe("Git asks", () => {
  const WRITE: ToolCall = { id: "c4", name: "write_file", arguments: { path: "src/csv.ts", content: "x" } };
  const branch = { current: "main", proposed: "outrein/fix-csv-quoting", changed: 2 };

  it("offers a branch off main, with branching as the default and Esc to stay", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(<ToolCallCard call={WRITE} result={undefined} awaitingApproval approvalHint={{ branch }} running model="qwen4" onDecide={onDecide} />);
    expect(screen.getByText("qwen4 is about to change files on main")).toBeTruthy();
    expect(screen.getByText("outrein/fix-csv-quoting")).toBeTruthy();
    expect(screen.getByText(/2 uncommitted files come along/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Always allow" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Make branch" }));
    await user.click(screen.getByRole("button", { name: "Stay on main" }));
    expect(onDecide).toHaveBeenLastCalledWith("stay");
    await user.keyboard("{Escape}");
    expect(onDecide).toHaveBeenLastCalledWith("stay");
    await user.click(screen.getByRole("button", { name: "Make branch" }));
    expect(onDecide).toHaveBeenLastCalledWith("branch");
  });

  it("says why git safety asks and offers no always-allow or rule", () => {
    const RESET: ToolCall = { id: "c5", name: "run_shell", arguments: { command: "git reset --hard HEAD~1" } };
    render(
      <ToolCallCard
        call={RESET}
        result={undefined}
        awaitingApproval
        approvalHint={{ suggestedPattern: "git reset *", gitSafety: "reset --hard throws away uncommitted work" }}
        running
        onDecide={vi.fn()}
      />,
    );
    expect(screen.getByText(/Git safety asks first: reset --hard throws away uncommitted work/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Always allow" })).toBeNull();
    expect(screen.queryByRole("button", { name: /save a rule/i })).toBeNull();
    expect(screen.getByRole("button", { name: "Allow once" })).toBeTruthy();
  });
});
