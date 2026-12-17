import { describe, expect, it, vi } from "vitest";
import { act, render, screen } from "@testing-library/react";
import { MessageList } from "./MessageList";
import { greetingPip } from "../ui/greeting";
import type { Message } from "../api";

const at = (s: number) => new Date(2026, 0, 1, 0, 0, s).toISOString();
const msg = (id: string, role: Message["role"], extra: Partial<Message> = {}): Message =>
  ({
    id,
    conversationId: "c",
    role,
    content: "",
    model: role === "assistant" ? "ollama::qwen3" : null,
    createdAt: at(Number(id.slice(1))),
    toolCalls: null,
    toolCallId: null,
    ...extra,
  }) as Message;

const base = { streamingModel: "ollama::qwen3", awaiting: new Set<string>(), notices: [], onDecide: () => {} };
const asked = [msg("m1", "user", { content: "Hi" })];
const answered = [...asked, msg("m2", "assistant", { content: "Hello there." })];
const foot = () => screen.queryByTestId("pip-foot")?.getAttribute("data-pip") ?? null;

describe("Pip in the chat", () => {
  it("sits beside the status line before any words, then at the foot while writing", () => {
    const { rerender, container } = render(<MessageList {...base} messages={asked} streamingText="" />);
    expect(foot()).toBeNull();
    expect(container.querySelector(".engraved-thinking")).toBeTruthy();
    rerender(<MessageList {...base} messages={asked} streamingText="Hel" />);
    expect(foot()).toBe("thinking");
  });

  it("works while a tool runs and listens while a step waits on the person", () => {
    const calling = [...asked, msg("m2", "assistant", { toolCalls: [{ id: "t1", name: "bash", arguments: { cmd: "ls" } }] } as Partial<Message>)];
    const { rerender, container } = render(<MessageList {...base} messages={calling} streamingText="ok" />);
    expect(foot()).toBe("working");
    rerender(<MessageList {...base} messages={calling} streamingText="" awaiting={new Set(["t1"])} />);
    expect(foot()).toBeNull();
    expect(container.querySelectorAll(".engraved-listening")).toHaveLength(1);
  });

  it.each([
    ["web_search", "search"], ["grep", "search"], ["read_file", "journal"],
    ["write_file", "project"], ["delegate", "subagents"],
  ])("uses one illustration during %s and retires it on completion", (name, scene) => {
    const messages = [...asked, msg("m2", "assistant", {
      toolCalls: [{ id: "t1", name, arguments: {} }],
    } as Partial<Message>)];
    const { container, rerender } = render(<MessageList {...base} messages={messages} streamingText="" />);
    expect(container.querySelector("[data-scene]")?.getAttribute("data-scene")).toBe(scene);
    rerender(<MessageList {...base} messages={messages} streamingText="Working" />);
    expect(foot()).toBe(scene);
    expect(container.querySelectorAll(".pip")).toHaveLength(1);
    rerender(<MessageList {...base} messages={[...messages, msg("m3", "tool", { toolCallId: "t1" })]} streamingText="" />);
    expect(container.querySelector("[data-scene]")).toBeNull();
    expect(container.querySelector(".engraved-thinking")).toBeTruthy();
  });

  it("cheers when a run ends, rests after, and shows the error pose on failure", () => {
    vi.useFakeTimers();
    const { rerender } = render(<MessageList {...base} messages={answered} streamingText="Hello" />);
    rerender(<MessageList {...base} messages={answered} streamingText={null} />);
    expect(foot()).toBe("done");
    act(() => {
      vi.advanceTimersByTime(3000);
    });
    expect(foot()).toBe("idle");
    rerender(<MessageList {...base} messages={answered} streamingText={null} error="The model stopped." />);
    expect(foot()).toBe("error");
    vi.useRealTimers();
  });

  it("rests without cheering when an old chat opens", () => {
    render(<MessageList {...base} messages={answered} streamingText={null} />);
    expect(foot()).toBe("idle");
  });

  it("is not shown in an empty chat", () => {
    render(<MessageList {...base} messages={[]} streamingText={null} />);
    expect(foot()).toBeNull();
  });
});

describe("greetingPip", () => {
  it("matches the greeting", () => {
    expect(greetingPip("late")).toBe("dreaming");
    expect(greetingPip("slept")).toBe("waking");
    expect(greetingPip("working")).toBe("working");
    expect(greetingPip("morning")).toBe("idle");
  });
});
