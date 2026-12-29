import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Message, TurnVersions } from "../api";
import { MessageList, turnEnds } from "./MessageList";

function msg(id: string, role: Message["role"], content: string, extra: Partial<Message> = {}): Message {
  return { id, conversationId: "c", role, content, model: role === "assistant" ? "ollama::qwen3:8b" : null, createdAt: "2026-12-13T00:00:00Z", ...extra } as Message;
}

const CHAT: Message[] = [
  msg("u1", "user", "first"),
  msg("a1", "assistant", "one"),
  msg("u2", "user", "second"),
  msg("a2", "assistant", "", { toolCalls: [{ id: "t", name: "read_file", arguments: {} }] } as Partial<Message>),
  msg("t2", "tool", "file text", { toolCallId: "t", toolName: "read_file", toolOk: true } as Partial<Message>),
  msg("a3", "assistant", "two"),
];

const VERSIONS: TurnVersions[] = [{ anchorId: "a1", turnId: "u2", current: 2, total: 3, prev: "b1", next: "b3" }];

function renderChat(props: Partial<Parameters<typeof MessageList>[0]> = {}) {
  return render(
    <MessageList
      messages={CHAT}
      streamingText={null}
      streamingModel=""
      awaiting={new Set()}
      notices={[]}
      onDecide={() => {}}
      retryModels={[
        { key: "ollama::qwen3:8b", name: "qwen3:8b" },
        { key: "ollama::llama3.1:8b", name: "llama3.1:8b" },
      ]}
      currentModel="ollama::qwen3:8b"
      {...props}
    />,
  );
}

describe("turnEnds", () => {
  it("maps the last reply of each turn to the message that started it", () => {
    expect([...turnEnds(CHAT)]).toEqual([
      [1, "u1"],
      [5, "u2"],
    ]);
  });
});

describe("Reply actions", () => {
  it("reads a reply aloud, and stops the one being read", async () => {
    const user = userEvent.setup();
    const onSpeak = vi.fn();
    renderChat({ onRetry: vi.fn(), onSpeak, speakingId: "a1" });
    const bars = screen.getAllByRole("toolbar", { name: "Reply actions" });
    await user.click(within(bars[1]).getByRole("button", { name: "Read aloud" }));
    expect(onSpeak).toHaveBeenLastCalledWith("a3", "two");
    await user.click(within(bars[0]).getByRole("button", { name: "Stop reading" }));
    expect(onSpeak).toHaveBeenLastCalledWith("a1", "one");
  });

  it("retries a turn with the same model or another one", async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    renderChat({ onRetry });
    const bars = screen.getAllByRole("toolbar", { name: "Reply actions" });
    expect(bars).toHaveLength(2);
    await user.click(within(bars[1]).getByRole("button", { name: "Retry" }));
    expect(onRetry).toHaveBeenLastCalledWith("u2", undefined);
    await user.click(within(bars[0]).getByRole("button", { name: "Retry with another model" }));
    await user.click(screen.getByRole("menuitem", { name: "llama3.1:8b" }));
    expect(onRetry).toHaveBeenLastCalledWith("u1", "ollama::llama3.1:8b");
  });

  it("branches through the turn's last message", async () => {
    const user = userEvent.setup();
    const onBranch = vi.fn();
    renderChat({ onBranch });
    const bars = screen.getAllByRole("toolbar", { name: "Reply actions" });
    await user.click(within(bars[0]).getByRole("button", { name: "Branch into a new chat" }));
    expect(onBranch).toHaveBeenLastCalledWith("a1");
    await user.click(within(bars[1]).getByRole("button", { name: "Branch into a new chat" }));
    expect(onBranch).toHaveBeenLastCalledWith("a3");
  });

  it("moves between versions of a turn", async () => {
    const user = userEvent.setup();
    const onSwitchVersion = vi.fn();
    renderChat({ onRetry: () => {}, versions: VERSIONS, onSwitchVersion });
    const nav = screen.getByRole("group", { name: "Version 2 of 3" });
    expect(nav.textContent).toContain("2 / 3");
    await user.click(within(nav).getByRole("button", { name: "Previous version" }));
    expect(onSwitchVersion).toHaveBeenLastCalledWith("b1");
    await user.click(within(nav).getByRole("button", { name: "Next version" }));
    expect(onSwitchVersion).toHaveBeenLastCalledWith("b3");
  });

  it("hides the newest turn's actions while its reply is running", () => {
    renderChat({ onRetry: () => {}, streamingText: "" });
    expect(screen.getAllByRole("toolbar", { name: "Reply actions" })).toHaveLength(1);
  });

  it("edits a message and sends it again", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    renderChat({ onEdit });
    await user.click(screen.getAllByRole("button", { name: "Edit message" })[1]);
    const box = screen.getByRole("textbox", { name: "Edit message" });
    await user.clear(box);
    await user.type(box, "second, but shorter{Enter}");
    expect(onEdit).toHaveBeenCalledWith("u2", "second, but shorter");
  });

  it("cancels an edit with Escape", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    renderChat({ onEdit });
    await user.click(screen.getAllByRole("button", { name: "Edit message" })[0]);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("textbox", { name: "Edit message" })).toBeNull();
    expect(onEdit).not.toHaveBeenCalled();
  });
});
