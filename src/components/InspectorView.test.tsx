import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { RunSummary, TraceView } from "../api";
import { ChromeProvider } from "./frame";
import { InspectorView } from "./InspectorView";

const RUNS: RunSummary[] = [
  { id: "chat-1", kind: "chat", title: "What is 17 × 23?", subtitle: "qwen2.5:7b", createdAt: "2026-12-11T08:00:00Z" },
  { id: "probe-1", kind: "probe", title: "6 probes", subtitle: "2 models", createdAt: "2026-12-11T07:40:00Z" },
];

const TRACE: TraceView = {
  id: "trace",
  conversationId: "chat-1",
  source: "chat",
  title: "What is 17 × 23?",
  model: "qwen2.5:7b",
  createdAt: "2026-12-11T08:00:00Z",
  origin: "recorded",
  steps: [{ kind: "template", title: "Messages sent", body: "<|user|>\nHello\n", atMs: 4, durationMs: null }],
};

describe("Runs list", () => {
  it("moves the selection with the arrow keys", async () => {
    const user = userEvent.setup();
    render(
      <ChromeProvider>
        <InspectorView onOpenChat={vi.fn()} fixtureRuns={RUNS} fixtureTrace={TRACE} />
      </ChromeProvider>,
    );
    const list = screen.getByRole("listbox", { name: "Runs" });
    expect(screen.getAllByText("Messages sent").length).toBeGreaterThan(0);
    list.focus();
    await user.keyboard("{ArrowDown}");
    const options = screen.getAllByRole("option");
    expect(options[1].getAttribute("aria-selected")).toBe("true");
  });
});
