import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import type { ModelEntry, Stuck } from "../api";
import { hintDraft, strongerModels } from "../ui/stuck";
import { MessageList } from "./MessageList";

const stuck: Stuck = { kind: "repeat", text: "I stopped because the same step kept repeating." };
const model = (name: string, gb: number, extra: Partial<ModelEntry> = {}) =>
  ({ key: `ollama::${name}`, name, size: gb * 1e9, fit: "fits", ...extra }) as ModelEntry;

function show(stronger: ModelEntry[] = [], streamingText: string | null = null) {
  const actions = { stronger, onHint: vi.fn(), onStronger: vi.fn(), onSmallerSteps: vi.fn(), onKeep: vi.fn() };
  render(
    <MessageList
      messages={[]}
      streamingModel="ollama::small"
      awaiting={new Set()}
      notices={[]}
      onDecide={() => {}}
      streamingText={streamingText}
      stuck={stuck}
      stuckActions={actions}
    />,
  );
  return actions;
}

describe("StuckNote", () => {
  it("says why the turn stopped and offers the ways on", () => {
    const actions = show();
    expect(screen.getByText(stuck.text)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again with a hint" }));
    fireEvent.click(screen.getByRole("button", { name: "Break it into smaller steps" }));
    fireEvent.click(screen.getByRole("button", { name: "Keep the best answer" }));
    expect(actions.onHint).toHaveBeenCalledOnce();
    expect(actions.onSmallerSteps).toHaveBeenCalledOnce();
    expect(actions.onKeep).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
  });

  it("switches model only when one is picked from the menu", () => {
    const actions = show([model("big", 20)]);
    fireEvent.click(screen.getByRole("button", { name: "Use a stronger model" }));
    expect(actions.onStronger).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("menuitem", { name: /big/ }));
    expect(actions.onStronger).toHaveBeenCalledWith("ollama::big");
  });

  it("leaves the stronger model out when there is none", () => {
    show();
    expect(screen.queryByRole("button", { name: "Use a stronger model" })).toBeNull();
  });

  it("is hidden while a turn runs", () => {
    show([], "");
    expect(screen.queryByText(stuck.text)).toBeNull();
  });
});

describe("strongerModels", () => {
  it("lists bigger chat models that fit, the next size up first", () => {
    const list = [
      model("small", 5),
      model("same", 5.5),
      model("huge", 60, { fit: "spill" }),
      model("large", 20),
      model("medium", 9),
      model("embed", 12, { capabilities: { embeddings: true } as ModelEntry["capabilities"] }),
    ];
    expect(strongerModels(list, "ollama::small").map((m) => m.name)).toEqual(["medium", "large"]);
    expect(strongerModels(list, "ollama::gone")).toEqual([]);
  });
});

it("starts a hint that fits the reason", () => {
  expect(hintDraft("failing")).toMatch(/kept failing.*Hint: $/);
});
