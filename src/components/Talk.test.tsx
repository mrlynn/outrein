import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Message } from "../api";
import { Talk } from "./Talk";
import { TalkAsks } from "./TalkAsks";

const ask = { id: "a", role: "assistant", content: "", toolCalls: [{ id: "run", name: "run_shell", arguments: { command: "npm test" } }] } as unknown as Message;
const base = { open: true, muted: false, level: 0, chat: "Chat", model: "Qwen", still: true };

function show(phase: "speaking" | "asking" | "thinking", awaiting = ["run"]) {
  const on = { onMute: vi.fn(), onCutIn: vi.fn(), onType: vi.fn(), onEnd: vi.fn(), onDecide: vi.fn(), onShow: vi.fn() };
  const asks = <TalkAsks messages={[ask]} awaiting={new Set(awaiting)} hints={{}} onDecide={on.onDecide} onShow={on.onShow} />;
  render(<Talk {...base} {...on} phase={phase} said={["Hello there."]} asks={asks} />);
  return on;
}

describe("the conversation screen", () => {
  it("doesn't blame the microphone when something else failed", () => {
    const { rerender } = render(<Talk {...base} phase="muted" problem={{ text: "Your Mac's disk is full.", failed: true }} />);
    expect(screen.getByRole("status").textContent).toBe("Something went wrong");
    rerender(<Talk {...base} phase="muted" problem={{ text: "I stopped listening because it was quiet." }} />);
    expect(screen.getByRole("status").textContent).toBe("Your microphone is off");
  });

  it("cuts in with Space", async () => {
    const on = show("speaking");
    await userEvent.keyboard(" ");
    expect(on.onCutIn).toHaveBeenCalledTimes(1);
  });

  it("says it is listening while Pip speaks, when cut-in is on", () => {
    render(<Talk {...base} phase="speaking" hearing said={["Hello there."]} onMute={() => {}} onCutIn={() => {}} onType={() => {}} onEnd={() => {}} />);
    expect(screen.getByText("Talk to cut in, or click Pip or press Space")).toBeTruthy();
  });

  it("shows the wait to the first sound when timing is on", () => {
    render(<Talk {...base} phase="speaking" said={["Hello there."]} timing={{ totalMs: 1380, ttsFirstMs: 1380, transcribeMs: 420 }} onMute={() => {}} onCutIn={() => {}} onType={() => {}} onEnd={() => {}} />);
    expect(screen.getByText("1.4 s to first sound")).toBeTruthy();
  });

  it("says Listening while Pip is ducked for possible speech", () => {
    render(<Talk {...base} phase="speaking" hearing ducked said={["Hello there."]} onMute={() => {}} onCutIn={() => {}} onType={() => {}} onEnd={() => {}} />);
    expect(screen.getByText("Listening…")).toBeTruthy();
  });

  it("never allows anything with Space, though Allow has the focus", async () => {
    const on = show("asking");
    expect(document.activeElement?.textContent).toBe("Allow once");
    await userEvent.keyboard(" ");
    expect(on.onDecide).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Allow once" }));
    expect(on.onDecide).toHaveBeenCalledWith("run", "approve");
  });

  it("denies with Escape and stays, and ends with it otherwise", async () => {
    const on = show("asking");
    await userEvent.keyboard("{Escape}");
    expect(on.onDecide).toHaveBeenCalledWith("run", "deny");
    expect(on.onEnd).not.toHaveBeenCalled();
  });

  it("points to the chat for a plan or edits to review", async () => {
    const on = show("asking", []);
    await userEvent.click(screen.getByRole("button", { name: "Show me" }));
    expect(on.onShow).toHaveBeenCalled();
  });
});
