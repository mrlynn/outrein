import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CALL, LISTENING, SOURCES } from "../listen.fixture";
import { listening } from "../ui/listen";
import { ListenDialog } from "./ListenDialog";
import { CallIntro, ListeningCard, TranscriptPane } from "./Listening";

const pane = { meeting: CALL, now: null, onStop: () => {}, onAllow: () => {}, onClose: () => {} };

describe("TranscriptPane", () => {
  it("stops a call that is on, and offers notes only afterwards", async () => {
    const onStop = vi.fn();
    const onNotes = vi.fn();
    const { rerender } = render(<TranscriptPane {...pane} now={LISTENING} onStop={onStop} onNotes={onNotes} />);
    expect(screen.getByText("I can record that on Thursday if somebody writes the script.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Write the notes" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(onStop).toHaveBeenCalledOnce();
    rerender(<TranscriptPane {...pane} onNotes={onNotes} />);
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Write the notes" }));
    expect(onNotes).toHaveBeenCalledOnce();
  });

  it("says which side is silent and opens the right settings", async () => {
    const onAllow = vi.fn();
    render(<TranscriptPane {...pane} now={{ ...LISTENING, silent: ["them"] }} onAllow={onAllow} />);
    expect(screen.getByRole("status").textContent).toContain("hear other apps");
    await userEvent.click(screen.getByRole("button", { name: "Open System Settings" }));
    expect(onAllow).toHaveBeenCalledWith("them");
  });

  it("doesn't claim to listen while the model downloads", () => {
    const now = { ...LISTENING, phase: "preparing" as const, download: 38 };
    const meeting = { ...CALL, lines: [] };
    render(
      <>
        <CallIntro meeting={meeting} now={now} onNotes={() => {}} canWrite />
        <TranscriptPane {...pane} meeting={meeting} now={now} />
      </>,
    );
    expect(screen.getByText("Pip is getting ready")).toBeTruthy();
    expect(screen.getByText("Getting the speech model, 38%.")).toBeTruthy();
    expect(screen.queryByText("Pip is listening")).toBeNull();
  });
});

describe("ListeningCard", () => {
  afterEach(() => act(() => listening.set(null)));

  it("shows only while Pip listens, and leads back to the call", async () => {
    const onOpen = vi.fn();
    const onStop = vi.fn();
    render(<ListeningCard onOpen={onOpen} onStop={onStop} />);
    expect(screen.queryByRole("region")).toBeNull();
    act(() => listening.set({ ...LISTENING, since: Date.now() - 65_000 }));
    expect(screen.getByText("Listening 01:05")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Show the transcript" }));
    expect(onOpen).toHaveBeenCalledWith("call-1");
    await userEvent.click(screen.getByRole("button", { name: "Stop listening" }));
    expect(onStop).toHaveBeenCalledOnce();
  });
});

describe("ListenDialog", () => {
  const props = { open: true, projects: [], projectId: null, onClose: () => {} };

  it("picks the call that is on and starts it", async () => {
    const onStart = vi.fn(async () => {});
    render(<ListenDialog {...props} load={async () => SOURCES} onStart={onStart} />);
    await screen.findByText("Zoom (on a call now)");
    await userEvent.click(screen.getByRole("button", { name: "Start listening" }));
    expect(onStart).toHaveBeenCalledWith({ target: "zoom", mic: null, project: null });
  });

  it("keeps the person's choice and can leave the microphone out", async () => {
    const onStart = vi.fn(async () => {
      throw "No microphone";
    });
    render(<ListenDialog {...props} load={async () => SOURCES} onStart={onStart} />);
    await screen.findByText("Zoom (on a call now)");
    await userEvent.click(screen.getByLabelText("Call"));
    await userEvent.click(screen.getByRole("option", { name: "Everything this Mac plays" }));
    await userEvent.click(screen.getByLabelText("Microphone"));
    await userEvent.click(screen.getByRole("option", { name: "None, only the others" }));
    await userEvent.click(screen.getByRole("button", { name: "Start listening" }));
    expect(onStart).toHaveBeenCalledWith({ target: "everything", mic: "off", project: null });
    expect(screen.getByRole("alert").textContent).toBe("No microphone");
  });

  it("says why this Mac can't listen", async () => {
    render(<ListenDialog {...props} load={async () => ({ ...SOURCES, problem: "Needs macOS 14.4" })} onStart={async () => {}} />);
    expect((await screen.findByRole("alert")).textContent).toBe("Needs macOS 14.4");
    expect(screen.queryByRole("button", { name: "Start listening" })).toBeNull();
  });
});
