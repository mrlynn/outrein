import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import type { Handoff } from "../api";
import { HANDOFF, STUCK_HANDOFF } from "../ui/handoffFixture";
import { MessageList } from "./MessageList";

function show(handoff: Handoff, stuck = false, streamingText: string | null = null) {
  const onHandoff = vi.fn();
  const onDeclineHandoff = vi.fn();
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
      onDeclineHandoff={onDeclineHandoff}
    />,
  );
  return { onHandoff, onDeclineHandoff, actions };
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

  it("is hidden while a turn runs", () => {
    show(HANDOFF, false, "");
    expect(screen.queryByText(HANDOFF.reason)).toBeNull();
  });
});
