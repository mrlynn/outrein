import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ProjectDesk } from "./ProjectDesk";
import { ProjectStyleCard } from "./ProjectStyle";
import { api, type DeskMessage, type DeskTurn } from "../api";

vi.mock("../api", async (orig) => {
  const real = await orig<typeof import("../api")>();
  return {
    ...real,
    api: {
      ...real.api,
      deskMessages: vi.fn(),
      deskSend: vi.fn(),
      deskDecide: vi.fn(),
      clearDesk: vi.fn(),
    },
  };
});

const proposal: DeskMessage = {
  id: "m2",
  projectId: "p1",
  role: "coordinator",
  text: "Here's a thread for it.",
  actions: [{ kind: "start", title: "Add sound", brief: "Add hit sounds.", threadId: null, status: "proposed", note: null }],
  threadId: null,
  createdAt: "2026-12-15T10:00:00Z",
};

function desk(onTurn = vi.fn(), onOpenThread = vi.fn()) {
  render(<ProjectDesk projectId="p1" projectName="Breakout" modelLabel="qwen3:8b" fallbackModel="m" version={0} onTurn={onTurn} onOpenThread={onOpenThread} />);
  return { onTurn, onOpenThread };
}

describe("ProjectDesk", () => {
  beforeEach(() => vi.clearAllMocks());

  it("sends a message and shows the reply with what it queued", async () => {
    vi.mocked(api.deskMessages).mockResolvedValue([]);
    const turn: DeskTurn = {
      messages: [
        { ...proposal, id: "m1", role: "person", text: "the ball sticks", actions: [] },
        { ...proposal, text: "Queued a fix.", actions: [{ ...proposal.actions[0], kind: "queue", title: "Fix paddle", status: "done", threadId: "t1", note: "Queued." }] },
      ],
      queued: true,
      stop: [],
    };
    vi.mocked(api.deskSend).mockResolvedValue(turn);
    const { onTurn, onOpenThread } = desk();
    expect(await screen.findByText(/Talk to Breakout as a whole/)).toBeTruthy();
    await userEvent.type(screen.getByRole("textbox", { name: "Message the project" }), "the ball sticks{Enter}");
    expect(api.deskSend).toHaveBeenCalledWith("p1", "the ball sticks", "m");
    expect(await screen.findByText("Queued a fix.")).toBeTruthy();
    expect(onTurn).toHaveBeenCalledWith(turn);
    const card = screen.getByLabelText("Thread queued: Fix paddle");
    await userEvent.click(within(card).getByRole("button", { name: "Open Thread" }));
    expect(onOpenThread).toHaveBeenCalledWith("t1");
  });

  it("starts a suggested thread from its card", async () => {
    vi.mocked(api.deskMessages).mockResolvedValue([proposal]);
    vi.mocked(api.deskDecide).mockResolvedValue({ ...proposal, actions: [{ ...proposal.actions[0], status: "done", threadId: "t2" }] });
    const { onTurn } = desk();
    const card = await screen.findByLabelText("Suggested thread: Add sound");
    await userEvent.click(within(card).getByRole("button", { name: "Start" }));
    expect(api.deskDecide).toHaveBeenCalledWith("m2", 0, true, false);
    await waitFor(() => expect(onTurn).toHaveBeenCalledWith({ messages: [], queued: true, stop: [] }));
    expect(await screen.findByLabelText("Thread queued: Add sound")).toBeTruthy();
  });

  it("keeps the text when the coordinator can't answer", async () => {
    vi.mocked(api.deskMessages).mockResolvedValue([]);
    vi.mocked(api.deskSend).mockRejectedValue(new Error("Pick a model for the project chat in Working style."));
    desk();
    const box = screen.getByRole("textbox", { name: "Message the project" });
    await userEvent.type(box, "status?{Enter}");
    expect((await screen.findByRole("alert")).textContent).toContain("Pick a model");
    expect((box as HTMLTextAreaElement).value).toBe("status?");
  });
});

describe("ProjectStyleCard", () => {
  it("is off by default and shows the coordinator dials once on", async () => {
    const onChange = vi.fn();
    const { rerender } = render(<ProjectStyleCard style={undefined} coordinatorModel={null} models={[]} onChange={onChange} />);
    expect((screen.getByRole("switch", { name: "Project chat" }) as HTMLInputElement).checked).toBe(false);
    expect(screen.queryByText("Start new threads")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Rarely" }));
    expect(onChange).toHaveBeenLastCalledWith({ coordinator: false, checkIn: "rarely", newThreads: "helps", updates: "normal" }, null);
    await userEvent.click(screen.getByRole("switch", { name: "Project chat" }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ coordinator: true }), null);
    rerender(<ProjectStyleCard style={{ coordinator: true, checkIn: "matters", newThreads: "helps", updates: "normal" }} coordinatorModel={null} models={[]} onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Only when I ask" }));
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ newThreads: "ask" }), null);
  });
});
