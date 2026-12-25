import { describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Handoff } from "../api";
import { CLOUD_HANDOFF, EITHER_HANDOFF, HANDOFF, STUCK_HANDOFF } from "../ui/handoffFixture";
import { MessageList } from "./MessageList";

function show(handoff: Handoff, stuck = false, streamingText: string | null = null) {
  const onHandoff = vi.fn();
  const onDeclineHandoff = vi.fn();
  const onCloud = vi.fn();
  const actions = { stronger: [], onHint: vi.fn(), onStronger: vi.fn(), onSmallerSteps: vi.fn(), onKeep: vi.fn() };
  render(
    <MessageList
      messages={[]}
      streamingModel="ollama::small"
      awaiting={new Set()}
      notices={[]}
      onDecide={() => {}}
      streamingText={streamingText}
      stuck={stuck ? { kind: "repeat", text: "I stopped." } : null}
      stuckActions={actions}
      handoff={handoff}
      onHandoff={onHandoff}
      onCloud={onCloud}
      onDeclineHandoff={onDeclineHandoff}
    />,
  );
  return { onHandoff, onCloud, onDeclineHandoff, actions };
}

describe("HandoffNote", () => {
  it("says why, and switches only on a yes", () => {
    const { onHandoff, onDeclineHandoff } = show(HANDOFF);
    expect(screen.getByText(HANDOFF.reason)).toBeTruthy();
    expect(screen.getByText(HANDOFF.detail)).toBeTruthy();
    expect(onHandoff).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(onDeclineHandoff).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: `Continue with ${HANDOFF.toName}` }));
    expect(onHandoff).toHaveBeenCalledOnce();
  });

  it("joins the stuck note instead of adding a second card", () => {
    const { onHandoff } = show(STUCK_HANDOFF, true);
    expect(screen.getAllByRole("group")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Not now" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: `Continue with ${STUCK_HANDOFF.toName}` }));
    expect(onHandoff).toHaveBeenCalledOnce();
  });

  it("says what the cloud costs and gets before a yes", () => {
    for (const stuck of [true, false]) {
      const { onHandoff, onCloud } = show(CLOUD_HANDOFF, stuck);
      expect(screen.getByText(/on your OpenRouter account. My guess is 1 cent/)).toBeTruthy();
      const what = screen.getByRole("button", { name: "What gets sent?" });
      expect(screen.queryByRole("list")).toBeNull();
      fireEvent.click(what);
      expect(screen.getByRole("list").textContent).toContain("Not your memories");
      expect(onCloud).not.toHaveBeenCalled();
      expect(screen.queryByRole("button", { name: /Continue with/ })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Send this one to GLM 5.3 Flash" }));
      expect(onCloud).toHaveBeenCalledOnce();
      expect(onHandoff).not.toHaveBeenCalled();
      cleanup();
    }
  });

  it("puts a bigger model here first, with the cloud beside it", () => {
    const { onHandoff, onCloud } = show(EITHER_HANDOFF);
    const names = screen.getAllByRole("button").map((b) => b.textContent);
    expect(names).toEqual(["What gets sent?", "Continue with qwen4:14b", "Send this one to GLM 5.3 Flash", "Not now"]);
    fireEvent.click(screen.getByRole("button", { name: "Continue with qwen4:14b" }));
    expect(onHandoff).toHaveBeenCalledOnce();
    expect(onCloud).not.toHaveBeenCalled();
  });

  it("is hidden while a turn runs", () => {
    show(HANDOFF, false, "");
    expect(screen.queryByText(HANDOFF.reason)).toBeNull();
  });
});
