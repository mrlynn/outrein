import { describe, expect, it } from "vitest";
import type { Message, ToolCall } from "../api";
import { describeCall, liveStatus } from "./work";

let n = 0;
function msg(role: Message["role"], extra: Partial<Message> = {}): Message {
  n += 1;
  return {
    id: `m${n}`,
    conversationId: "c",
    role,
    content: "",
    model: "ollama::qwen4:latest",
    createdAt: new Date(2026, 0, 1, 0, 0, n).toISOString(),
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
    ...extra,
  };
}

const call = (id: string, name: string, args: Record<string, unknown>): ToolCall => ({ id, name, arguments: args });

describe("describeCall", () => {
  it("says what a call does in plain words", () => {
    expect(describeCall(call("1", "read_file", { path: "src/game.js" }))).toBe("Reading src/game.js");
    expect(describeCall(call("1", "past_chats", { query: "tomato seedlings" }))).toBe("Looking back for “tomato seedlings”");
    expect(describeCall(call("1", "past_chats", {}))).toBe("Looking back at earlier chats");
    expect(describeCall(call("1", "list_dir", { path: "." }))).toBe("Looking at the project's files");
    expect(describeCall(call("1", "run_shell", { command: "npm   run build" }))).toBe("Running npm run build");
    expect(describeCall(call("1", "search_replace", { path: "/Users/me/code/breakout/lib/game.js" }))).toBe(
      "Editing …/breakout/lib/game.js",
    );
    expect(describeCall(call("1", "mystery", {}))).toBe("Using mystery");
  });
});

describe("liveStatus", () => {
  it("names the call that is running, then the step while the model decides", () => {
    const step = msg("assistant", { toolCalls: [call("a", "run_shell", { command: "npm test" })] });
    expect(liveStatus([step], 50)).toBe("Running npm test · step 1 of 50");
    const done = msg("tool", { toolCallId: "a", toolOk: true });
    expect(liveStatus([step, done], 50)).toBe("Deciding what to do next · step 1 of 50");
  });

  it("says Thinking before the first step and flags the last few steps", () => {
    expect(liveStatus([], 50)).toBe("Thinking");
    const steps: Message[] = [];
    for (let i = 0; i < 48; i++) {
      steps.push(msg("assistant", { toolCalls: [call(`c${i}`, "read_file", { path: "a" })] }));
      steps.push(msg("tool", { toolCallId: `c${i}`, toolOk: true }));
    }
    expect(liveStatus(steps, 50)).toBe("Deciding what to do next · step 48 of 50 · wrapping up");
  });
});
