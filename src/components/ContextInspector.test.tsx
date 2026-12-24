import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { ContextRecord } from "../api";
import { ContextChipButton, ContextInspector } from "./ContextInspector";
import { MessageList } from "./MessageList";

const deleteMemory = vi.fn(async () => {});
const omitFromChat = vi.fn(async () => {});

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      deleteMemory: (id: string) => deleteMemory(id),
      omitFromChat: (conversationId: string, kind: string, reference: string) =>
        omitFromChat(conversationId, kind, reference),
    },
  };
});

const record: ContextRecord = {
  id: "rec1",
  conversationId: "c1",
  messageId: "a1",
  window: 8000,
  used: 6200,
  truncated: false,
  compacted: false,
  createdAt: "2026-12-11T08:00:04Z",
  parts: [
    { kind: "system", label: "System instructions", tokens: 820, hash: "sys", text: "You are Outrein." },
    {
      kind: "memory",
      label: "Memories used",
      tokens: 12,
      hash: "mem",
      children: [
        {
          kind: "memory",
          label: "Prefers metric units.",
          tokens: 12,
          hash: "m1",
          refKind: "memory",
          refId: "m-metric",
          text: "Prefers metric units.",
        },
      ],
    },
    {
      kind: "file",
      label: "Attached files",
      tokens: 40,
      hash: "files",
      children: [
        {
          kind: "file",
          label: "recipe.md",
          tokens: 40,
          hash: "f1",
          refKind: "attachment",
          refId: "u1:recipe.md",
          text: "Tomato soup.",
        },
      ],
    },
    {
      kind: "memory",
      label: "Lives in eastern Pennsylvania (zone 7a).",
      tokens: 0,
      hash: "drop",
      dropped: true,
      reason: "Left out to fit this model's context window.",
      text: "Lives in eastern Pennsylvania (zone 7a).",
      refKind: "memory",
      refId: "m-zone",
    },
  ],
};

describe("What the model saw", () => {
  it("shows a quiet chip with how full the window was", () => {
    render(<ContextChipButton used={6200} window={8000} onClick={() => {}} />);
    expect(screen.getByRole("button", { name: "What the model saw, 6.2k of 8k" })).toBeTruthy();
  });

  it("lists each part, expands the text, and can forget a memory", async () => {
    const user = userEvent.setup();
    const onOpenMemory = vi.fn();
    render(<ContextInspector record={record} conversationId="c1" onClose={() => {}} onOpenMemory={onOpenMemory} />);
    expect(screen.getByRole("dialog", { name: "What the model saw" })).toBeTruthy();
    expect(screen.getByText("6.2k of 8k")).toBeTruthy();
    expect(screen.getByText("System instructions")).toBeTruthy();
    expect(screen.getByText(/Left out to fit this model's context window/)).toBeTruthy();

    await user.click(screen.getByRole("button", { name: /Memories used/ }));
    await user.click(screen.getByRole("button", { name: /Prefers metric units/ }));
    expect(screen.getAllByText("Prefers metric units.").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Don't remember this" }));
    expect(deleteMemory).toHaveBeenCalledWith("m-metric");

    await user.click(screen.getByRole("button", { name: /Attached files/ }));
    await user.click(screen.getByRole("button", { name: /recipe.md/ }));
    const omitButtons = screen.getAllByRole("button", { name: "Leave this out next time" });
    await user.click(omitButtons[omitButtons.length - 1]);
    expect(omitFromChat).toHaveBeenCalledWith("c1", "file", "recipe.md");

    await user.click(screen.getByRole("button", { name: "Open in Memory" }));
    expect(onOpenMemory).toHaveBeenCalledWith("m-metric");
  });

  it("closes with Escape", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<ContextInspector record={record} conversationId="c1" onClose={onClose} />);
    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();
  });

  it("puts the chip under an assistant answer", async () => {
    const user = userEvent.setup();
    const onOpenSeen = vi.fn();
    render(
      <MessageList
        messages={[
          {
            id: "u1",
            conversationId: "c1",
            role: "user",
            content: "Which measuring cups should I use?",
            model: null,
            createdAt: "2026-12-11T08:00:00Z",
            toolCalls: null,
            toolCallId: null,
            toolName: null,
            toolOk: null,
          },
          {
            id: "a1",
            conversationId: "c1",
            role: "assistant",
            content: "Use the metric cups.",
            model: "ollama::qwen2.5:7b",
            createdAt: "2026-12-11T08:00:04Z",
            toolCalls: null,
            toolCallId: null,
            toolName: null,
            toolOk: null,
          },
        ]}
        streamingText={null}
        streamingModel=""
        awaiting={new Set()}
        notices={[]}
        onDecide={() => {}}
        contextChips={[{ messageId: "a1", used: 6200, window: 8000, truncated: false }]}
        onOpenSeen={onOpenSeen}
      />,
    );
    await user.click(screen.getByRole("button", { name: /What the model saw/ }));
    expect(onOpenSeen).toHaveBeenCalledWith("a1");
  });
});
