import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Message, Profile } from "../api";
import { ASSISTANTS } from "../assistants-fixture";
import { MessageList } from "./MessageList";

const msg = (id: string, role: string, content: string, extra: Partial<Message> = {}) =>
  ({ id, role, content, model: null, createdAt: "2026-12-25T10:00:00Z", ...extra }) as unknown as Message;

const chat = (toolOk: boolean) => [
  msg("1", "user", "Create me an assistant that edits"),
  msg("2", "assistant", "", { toolCalls: [{ id: "c", name: "create_assistant", arguments: { request: "Create me an assistant that edits" } }] }),
  msg("3", "tool", "Made the assistant Wren [wren]. The person can talk to it.", { toolCallId: "c", toolName: "create_assistant", toolOk }),
  msg("4", "assistant", "**Wren** is ready."),
];

function show(all: Profile[], toolOk = true, streamingText: string | null = null) {
  const talk = vi.fn();
  const edit = vi.fn();
  render(
    <MessageList
      messages={chat(toolOk)}
      streamingText={streamingText}
      streamingModel=""
      awaiting={new Set()}
      notices={[]}
      onDecide={() => {}}
      assistantActions={{ all, talk, edit }}
    />,
  );
  return { talk, edit };
}
const card = () => screen.queryByRole("group", { name: "Wren, a new assistant" });

describe("an assistant made by asking", () => {
  it("stands under the answer, to talk to or edit", async () => {
    const { talk, edit } = show(ASSISTANTS);
    expect(card()).not.toBeNull();
    expect(screen.getByText(/worked out an assistant/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Talk to Wren" }));
    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    expect(talk.mock.calls[0][0].id).toBe("wren");
    expect(edit.mock.calls[0][0].id).toBe("wren");
  });

  it("has no card once it's deleted, when none was made, or before the answer is done", () => {
    show(ASSISTANTS.filter((p) => p.id !== "wren"));
    show(ASSISTANTS, false);
    show(ASSISTANTS, true, "");
    expect(card()).toBeNull();
  });
});
