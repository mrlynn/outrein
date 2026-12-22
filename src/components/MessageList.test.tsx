import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { MessageList } from "./MessageList";

const base = {
  messages: [],
  streamingModel: "ollama::qwen3",
  awaiting: new Set<string>(),
  notices: ["Stopped after 50 tool steps without a final answer."],
  onDecide: () => {},
};

describe("MessageList step limit", () => {
  it("offers Continue after a turn stops at its step limit", () => {
    const onContinue = vi.fn();
    render(<MessageList {...base} streamingText={null} stepLimit={50} onContinue={onContinue} />);
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(onContinue).toHaveBeenCalledOnce();
    expect(screen.getByText(/another 50 steps/)).toBeTruthy();
  });

  it("hides Continue while a turn is running or when no limit was hit", () => {
    const { rerender } = render(<MessageList {...base} streamingText="" stepLimit={50} onContinue={() => {}} />);
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    rerender(<MessageList {...base} streamingText={null} stepLimit={null} onContinue={() => {}} />);
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });
});

describe("MessageList agent steps", () => {
  const at = (s: number) => new Date(2026, 0, 1, 0, 0, s).toISOString();
  const m = (id: string, role: "user" | "assistant" | "tool", extra: Record<string, unknown> = {}) => ({
    id,
    conversationId: "c",
    role,
    content: "",
    model: role === "assistant" ? "ollama::qwen4:latest" : null,
    createdAt: at(Number(id.slice(1))),
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
    ...extra,
  });
  const read = (id: string, path: string) => ({ id, name: "read_file", arguments: { path } });
  const turn = [
    m("m1", "user", { content: "finish the game" }),
    m("m2", "assistant", { content: "Listing the project first.", toolCalls: [read("a", "lib/game.js")], tokens: { tokens: [] } }),
    m("m3", "tool", { toolCallId: "a", toolOk: true, content: "x" }),
    m("m4", "assistant", { content: "", toolCalls: [read("b", "src/gameLogic.js")], tokens: { tokens: [] } }),
    m("m5", "tool", { toolCallId: "b", toolOk: true, content: "y" }),
    m("m6", "assistant", { content: "<think>hmm</think>", toolCalls: [read("c", "package.json")] }),
    m("m7", "tool", { toolCallId: "c", toolOk: true, content: "z" }),
  ];

  it("names the model once per turn instead of above every tool step", () => {
    render(<MessageList {...base} notices={[]} messages={turn as never} streamingText="" foldWork={false} />);
    expect(screen.getAllByText("qwen4:latest")).toHaveLength(1);
    expect(screen.getByText("Listing the project first.")).toBeTruthy();
  });

  it("groups a streak of the same tool into one quiet line", () => {
    const scans = [0, 1, 2, 3].flatMap((i) => [
      m(`a${i}`, "assistant", { toolCalls: [{ id: `s${i}`, name: "analyze_meter", arguments: { lines: ["A short synthetic line"] } }] }),
      m(`t${i}`, "tool", { toolCallId: `s${i}`, toolOk: true, content: "The strip shows how the line sits." }),
    ]);
    render(<MessageList {...base} notices={[]} messages={[m("u", "user", { content: "Write a short poem." }), ...scans] as never} streamingText={null} foldWork={false} />);
    expect(screen.getByRole("button", { name: "Checked the rhythm" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Checked the rhythm" }).getAttribute("aria-expanded")).toBe("false");
  });

  it("shows what the agent is doing while it runs", () => {
    const running = [...turn, m("m8", "assistant", { content: "Running the build.", toolCalls: [{ id: "d", name: "run_shell", arguments: { command: "npm run build" } }] })];
    render(<MessageList {...base} notices={[]} messages={running as never} streamingText="" maxSteps={50} />);
    expect(screen.getByRole("status").textContent).toBe("Running npm run build · step 4 of 50");
  });
});
