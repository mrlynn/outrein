import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ASSISTANTS, LETTER_CHAT } from "../assistants-fixture";
import { PipPreferences, type PipStyle } from "../art/pip/Pip";
import { AssistantBird } from "../art/AssistantBird";
import { AssistantButton, AssistantPerch } from "./Assistants";
import { MessageList } from "./MessageList";

const wren = ASSISTANTS[2];

describe("AssistantPerch", () => {
  it("picks an assistant, or Pip", async () => {
    const onPick = vi.fn();
    const onNew = vi.fn();
    render(<AssistantPerch birds={[null, wren]} onPick={onPick} onNew={onNew} />);
    await userEvent.click(screen.getByRole("button", { name: "Talk to Wren" }));
    await userEvent.click(screen.getByRole("button", { name: "Talk to Pip" }));
    expect(onPick.mock.calls).toEqual([["wren"], [null]]);
    await userEvent.click(screen.getByRole("button", { name: "New assistant" }));
    expect(onNew).toHaveBeenCalled();
  });
});

describe("AssistantButton", () => {
  it("names who you're talking to and lists everyone", async () => {
    const onPick = vi.fn();
    const onEdit = vi.fn();
    render(<AssistantButton profiles={ASSISTANTS} current={wren} onPick={onPick} onNew={() => {}} onEdit={onEdit} />);
    const button = screen.getByRole("button", { name: "Assistant: Wren. Choose assistant" });
    await userEvent.click(button);
    const items = within(screen.getByRole("menu")).getAllByRole("menuitem");
    expect(items.map((i) => i.textContent)).toEqual([
      "PipHelps with anything",
      "RookReads code and looks for what breaks",
      "ScoutLooks things up and shows the source",
      "WrenEdits your writing and keeps your voice",
      "New assistant…",
      "Edit Wren…",
    ]);
    await userEvent.click(items[0]);
    expect(onPick).toHaveBeenCalledWith(null);
    await userEvent.click(button);
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit Wren…" }));
    expect(onEdit).toHaveBeenCalledWith("wren");
  });
});

describe("AssistantBird", () => {
  const draw = (style: PipStyle, who = wren) =>
    render(
      <PipPreferences.Provider value={{ style, interval: 30, paused: false, update: () => {} }}>
        <AssistantBird who={who} />
      </PipPreferences.Provider>,
    ).getByTestId("assistant-bird");
  it("draws the bird", () => {
    expect(draw("illustrated").getAttribute("data-look")).toBe("reader");
  });
  it("shows an initial when birds are off", () => {
    expect(draw("hidden").textContent).toBe("W");
  });
  it("falls back to the emoji", () => {
    expect(draw("illustrated", { ...wren, look: null, icon: "🧪" }).textContent).toBe("🧪");
  });
});

describe("replies", () => {
  it("name the assistant that wrote them, and only those", () => {
    render(<MessageList messages={LETTER_CHAT} streamingText={null} streamingModel="" awaiting={new Set()} notices={[]} onDecide={() => {}} />);
    expect(screen.getAllByText("qwen3:8b")).toHaveLength(2);
    expect(screen.getAllByText("Wren")).toHaveLength(1);
  });
});
