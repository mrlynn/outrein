import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ModeSwitch, nextMode } from "./ModeSwitch";
import { MessageList, workTurns } from "./MessageList";
import { Sidebar } from "./Sidebar";
import { StaticFeatures } from "../features";
import { runState } from "../runState";
import { formatDuration, summarizeWork } from "../ui/work";
import { notificationBody } from "../notify";
import type { Conversation, Message, ToolCall } from "../api";

const T0 = Date.parse("2026-12-13T10:00:00Z");
let n = 0;
function msg(role: Message["role"], extra: Partial<Message> = {}, at = 0): Message {
  n += 1;
  return {
    id: `m${n}`,
    conversationId: "c",
    role,
    content: "",
    model: role === "assistant" ? "ollama::qwen3:8b" : null,
    createdAt: new Date(T0 + at * 1000).toISOString(),
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
    ...extra,
  };
}
function call(id: string, name: string, args: Record<string, unknown> = {}): ToolCall {
  return { id, name, arguments: args };
}

function agentTurn() {
  return [
    msg("user", { content: "Fix the flaky test" }, 0),
    msg("assistant", { content: "Reading the test first.", toolCalls: [call("a", "read_file", { path: "t.rs" }), call("b", "read_file", { path: "lib.rs" })] }, 2),
    msg("tool", { toolCallId: "a", toolName: "read_file", toolOk: true, content: "…" }, 3),
    msg("tool", { toolCallId: "b", toolName: "read_file", toolOk: true, content: "…" }, 3),
    msg("assistant", { toolCalls: [call("c", "search_replace", { path: "t.rs" }), call("d", "run_shell", { command: "cargo test" })] }, 20),
    msg("tool", { toolCallId: "c", toolName: "search_replace", toolOk: true, content: "ok" }, 21),
    msg("tool", { toolCallId: "d", toolName: "run_shell", toolOk: false, content: "1 failed" }, 40),
    msg("assistant", { content: "Fixed: the test raced the timer." }, 41),
  ];
}

afterEach(() => runState.reset());

describe("work summary", () => {
  it("counts files once and names what was done", () => {
    const s = summarizeWork(agentTurn());
    expect(s.text).toBe("read 2 files, edited 1, ran 1 command");
    expect(s.steps).toBe(4);
    expect(s.failed).toBe(1);
    expect(summarizeWork([msg("assistant", { toolCalls: [call("x", "write_file", { path: "a" })] })]).text).toBe("edited 1 file");
    expect(formatDuration(41)).toBe("41s");
    expect(formatDuration(125)).toBe("2m 5s");
    expect(formatDuration(3720)).toBe("1h 2m");
  });

  it("finds the turns that used tools", () => {
    const ms = [msg("user", { content: "hi" }), msg("assistant", { content: "hello" }), ...agentTurn()];
    const turns = workTurns(ms);
    expect(turns.has(0)).toBe(false);
    expect(turns.get(3)).toMatchObject({ first: 3, final: 9, start: 2 });
  });
});

function renderList(messages: Message[], extra: Partial<Parameters<typeof MessageList>[0]> = {}) {
  return render(
    <StaticFeatures lab={false}>
      <MessageList messages={messages} streamingText={null} streamingModel="" awaiting={new Set()} notices={[]} onDecide={() => {}} {...extra} />
    </StaticFeatures>,
  );
}

describe("folded agent work", () => {
  it("shows one line for a finished turn and the steps when opened", async () => {
    renderList(agentTurn());
    const line = screen.getByRole("button", { name: /Worked for 41s · read 2 files, edited 1, ran 1 command · 1 failed/ });
    expect(line.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Reading the test first.")).toBeNull();
    expect(screen.getByText("Fixed: the test raced the timer.")).toBeTruthy();
    await userEvent.click(line);
    expect(line.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Reading the test first.")).toBeTruthy();
  });

  it("keeps a turn open while it runs or waits for an approval", () => {
    const turn = agentTurn().slice(0, 5);
    const { unmount } = renderList(turn, { streamingText: "" });
    expect(screen.queryByRole("button", { name: /Worked for/ })).toBeNull();
    expect(screen.getByText("Reading the test first.")).toBeTruthy();
    unmount();
    renderList(turn, { awaiting: new Set(["d"]) });
    expect(screen.queryByRole("button", { name: /Worked for/ })).toBeNull();
  });

  it("can start unfolded", () => {
    renderList(agentTurn(), { foldWork: false });
    expect(screen.getByRole("button", { name: /Worked for/ }).getAttribute("aria-expanded")).toBe("true");
  });
});

describe("mode switch", () => {
  it("moves between Chat, Plan and Goal with clicks and arrow keys", async () => {
    const onChange = vi.fn();
    render(<ModeSwitch mode="plan" onChange={onChange} />);
    const group = screen.getByRole("radiogroup", { name: "Mode" });
    expect(within(group).getByRole("radio", { name: "Plan" }).getAttribute("aria-checked")).toBe("true");
    await userEvent.click(within(group).getByRole("radio", { name: "Goal" }));
    expect(onChange).toHaveBeenLastCalledWith("goal");
    within(group).getByRole("radio", { name: "Plan" }).focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(onChange).toHaveBeenLastCalledWith("chat");
    expect(nextMode("chat")).toBe("plan");
    expect(nextMode("goal")).toBe("chat");
  });
});

const now = new Date().toISOString();
const conv = (id: string, title: string): Conversation => ({
  id,
  title,
  model: null,
  workspace: null,
  profileId: null,
  compareGroup: null,
  reviewEdits: null,
  planFirst: null,
  createdAt: now,
  updatedAt: now,
});

describe("sidebar marks", () => {
  it("shows a spinner while a chat works and a dot when it finished in the background", () => {
    render(
      <StaticFeatures lab={false}>
        <Sidebar
          conversations={[conv("a", "Alpha"), conv("b", "Beta")]}
          selectedId="a"
          search=""
          onSearch={() => {}}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={{ modelCount: 1, reachable: [], unreachable: [], loading: false }}
          section="chat"
          onSection={() => {}}
        />
      </StaticFeatures>,
    );
    act(() => runState.start("b"));
    expect(screen.getByLabelText("Working")).toBeTruthy();
    const done = vi.fn();
    const off = runState.onFinish(done);
    act(() => runState.finish({ conversationId: "b", background: true, cancelled: false, failed: false }));
    expect(screen.queryByLabelText("Working")).toBeNull();
    expect(screen.getByRole("img", { name: "New reply" })).toBeTruthy();
    expect(done).toHaveBeenCalledWith(expect.objectContaining({ conversationId: "b", background: true }));
    act(() => runState.seen("b"));
    expect(screen.queryByRole("img", { name: "New reply" })).toBeNull();
    off();
  });

  it("leaves no dot for a stopped run or one finished in view", () => {
    runState.start("x");
    runState.finish({ conversationId: "x", background: true, cancelled: true, failed: false });
    runState.start("y");
    runState.finish({ conversationId: "y", background: false, cancelled: false, failed: false });
    expect(runState.get().unseen.size).toBe(0);
  });
});

describe("notification text", () => {
  it("drops reasoning and Markdown and stays short", () => {
    expect(notificationBody("<think>hmm</think>**Fixed**: the `timer` raced.")).toBe("Fixed: the timer raced.");
    expect(notificationBody("x".repeat(300)).length).toBe(140);
  });
});
