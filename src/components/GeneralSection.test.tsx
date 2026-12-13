import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { StaticFeatures, useFeatures } from "../features";
import { GeneralSection } from "./GeneralSection";
import { MessageList } from "./MessageList";
import type { Message } from "../api";

function LabState() {
  return <span data-testid="lab">{String(useFeatures().lab)}</span>;
}

const CHAT: Message[] = [
  { id: "u", conversationId: "c", role: "user", content: "Hi", createdAt: "2026-12-13T00:00:00Z" } as Message,
  { id: "a", conversationId: "c", role: "assistant", content: "Hello.", model: "ollama::qwen3:8b", createdAt: "2026-12-13T00:00:01Z" } as Message,
];

function renderChat(lab: boolean) {
  render(
    <StaticFeatures lab={lab}>
      <MessageList
        messages={CHAT}
        streamingText={null}
        streamingModel=""
        awaiting={new Set()}
        notices={[]}
        onDecide={() => {}}
        onInspect={() => {}}
        onComparePrompt={() => {}}
      />
    </StaticFeatures>,
  );
}

describe("Show Lab and learning", () => {
  it("turns on from Settings › General", async () => {
    const user = userEvent.setup();
    render(
      <StaticFeatures lab={false}>
        <GeneralSection />
        <LabState />
      </StaticFeatures>,
    );
    expect(screen.getByTestId("lab").textContent).toBe("false");
    await user.click(screen.getByRole("switch", { name: /Show Lab and learning/ }));
    expect(screen.getByTestId("lab").textContent).toBe("true");
  });

  it("hides run links and the token toggle on replies when off", () => {
    renderChat(false);
    expect(screen.queryByText("See how this run worked")).toBeNull();
    expect(screen.queryByText("Try another model")).toBeNull();
    expect(screen.queryByRole("button", { name: /Tokens/ })).toBeNull();
  });

  it("shows them when on", () => {
    renderChat(true);
    expect(screen.getByText("See how this run worked")).toBeTruthy();
    expect(screen.getByText("Try another model")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Tokens/ })).toBeTruthy();
  });
});
