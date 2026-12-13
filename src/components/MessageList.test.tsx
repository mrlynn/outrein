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
