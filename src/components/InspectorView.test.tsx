import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { RunSummary, TraceHead, TraceView } from "../api";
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
    expect(screen.getByRole("heading", { name: "What is 17 × 23?" })).toBeTruthy();
    expect(screen.getAllByText("Messages sent").length).toBeGreaterThan(0);
    list.focus();
    await user.keyboard("{ArrowDown}");
    const options = screen.getAllByRole("option");
    expect(options[1].getAttribute("aria-selected")).toBe("true");
  });

  it("lists every saved turn and opens the one that is picked", async () => {
    const user = userEvent.setup();
    const turns: TraceHead[] = [
      { id: "turn-1", title: "First prompt", model: "qwen2.5:7b", createdAt: "2026-12-11T08:00:00Z" },
      { id: "turn-2", title: "Follow-up", model: "qwen2.5:7b", createdAt: "2026-12-11T08:04:00Z" },
    ];
    const traces: Record<string, TraceView> = {
      "turn-1": {
        ...TRACE,
        id: "turn-1",
        title: "First prompt",
        steps: [{ kind: "model", title: "Model turn 1", body: "391", atMs: 20, durationMs: 12 }],
      },
      "turn-2": {
        ...TRACE,
        id: "turn-2",
        title: "Follow-up",
        steps: [{ kind: "model", title: "Model turn 1", body: "392", atMs: 20, durationMs: 12 }],
      },
    };
    render(
      <ChromeProvider>
        <InspectorView
          onOpenChat={vi.fn()}
          fixtureRuns={RUNS}
          fixtureTurns={turns}
          fixtureTraces={traces}
          fixtureSelected="chat-1"
        />
      </ChromeProvider>,
    );
    const list = screen.getByRole("listbox", { name: "Turns" });
    expect(list).toBeTruthy();
    expect(screen.getByText("392")).toBeTruthy();
    await user.click(screen.getByRole("option", { name: "1" }));
    expect(screen.getByText("391")).toBeTruthy();
    expect(screen.queryByText("392")).toBeNull();
  });

  it("exports the open trace as JSON", async () => {
    const user = userEvent.setup();
    const clicks: string[] = [];
    const create = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:trace");
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
    const original = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string) => {
      const node = original(tag);
      if (tag === "a") {
        node.click = () => {
          clicks.push((node as HTMLAnchorElement).download);
        };
      }
      return node;
    });
    render(
      <ChromeProvider>
        <InspectorView onOpenChat={vi.fn()} fixtureRuns={RUNS} fixtureTrace={TRACE} />
      </ChromeProvider>,
    );
    await user.click(screen.getByRole("button", { name: "Export JSON" }));
    expect(create).toHaveBeenCalled();
    expect(clicks[0]).toMatch(/\.json$/);
    create.mockRestore();
    revoke.mockRestore();
  });

  it("filters the list and keeps an empty run readable", async () => {
    const user = userEvent.setup();
    const runs: RunSummary[] = [
      ...RUNS,
      { id: "empty-1", kind: "chat", title: "A chat that recorded no steps", subtitle: "qwen2.5:7b", createdAt: "2026-12-11T08:10:00Z" },
      { id: "lab-1", kind: "lab", title: "Lab trial", subtitle: "Harness lab", createdAt: "2026-12-11T08:12:00Z" },
    ];
    render(
      <ChromeProvider>
        <InspectorView
          onOpenChat={vi.fn()}
          fixtureRuns={runs}
          fixtureTraces={{
            trace: TRACE,
            "empty-1": { ...TRACE, id: "empty-1", title: "A chat that recorded no steps", conversationId: "empty-1", steps: [] },
            "lab-1": { ...TRACE, id: "lab-1", title: "Lab trial", source: "lab", conversationId: null },
          }}
        />
      </ChromeProvider>,
    );
    await user.click(screen.getByRole("button", { name: "Lab" }));
    expect(screen.getByRole("option", { name: /Lab trial/ })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /What is 17/ })).toBeNull();
    expect(screen.getByRole("heading", { name: "Lab trial" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Chat" }));
    await user.click(screen.getByRole("option", { name: /A chat that recorded no steps/ }));
    expect(screen.getByText("No steps were recorded for this run.")).toBeTruthy();
  });

  it("shows an empty state when there are no runs", () => {
    render(
      <ChromeProvider>
        <InspectorView onOpenChat={vi.fn()} fixtureRuns={[]} />
      </ChromeProvider>,
    );
    expect(screen.getByText("No runs yet")).toBeTruthy();
  });
});
