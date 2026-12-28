import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { CALL, coming, HERE, LISTENING, MISSING, NAMES, SOURCES } from "../listen.fixture";
import { listening } from "../ui/listen";
import { listenModels } from "../ui/listenModels";
import { DownloadBadge, ListenModelsCard } from "./DownloadCard";
import { ListenDialog } from "./ListenDialog";
import { CallOffer } from "./SendPip";
import { CallIntro, ListeningCard, TranscriptPane } from "./Listening";

const pane = { meeting: CALL, now: null, onStop: () => {}, onAllow: () => {}, onName: () => {}, onClose: () => {} };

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

  it("doesn't claim to listen while the models load", () => {
    const now = { ...LISTENING, phase: "preparing" as const };
    const meeting = { ...CALL, lines: [] };
    render(
      <>
        <CallIntro meeting={meeting} now={now} onNotes={() => {}} canWrite />
        <TranscriptPane {...pane} meeting={meeting} now={now} />
      </>,
    );
    expect(screen.getByText("Pip is getting ready")).toBeTruthy();
    expect(screen.getByText("Loading the models.")).toBeTruthy();
    expect(screen.queryByText("Pip is listening")).toBeNull();
  });
});

describe("speakers", () => {
  it("numbers them until the person says who they are", async () => {
    const onName = vi.fn();
    const { rerender } = render(<TranscriptPane {...pane} onName={onName} />);
    expect(screen.queryByRole("button", { name: "You" })).toBeNull();
    await userEvent.click(screen.getAllByRole("button", { name: "Speaker 2" })[0]);
    await userEvent.type(screen.getByRole("textbox", { name: "Name for Speaker 2" }), " Theo {Enter}");
    expect(onName).toHaveBeenCalledExactlyOnceWith(2, "Theo");
    rerender(<TranscriptPane {...pane} onName={onName} meeting={{ ...CALL, names: NAMES }} />);
    expect(screen.queryByText(/Speaker/)).toBeNull();
    expect(screen.queryByText(/Click a name/)).toBeNull();
    await userEvent.click(screen.getAllByRole("button", { name: "Dana" })[0]);
    await userEvent.clear(screen.getByRole("textbox"));
    await userEvent.keyboard("{Enter}");
    expect(onName).toHaveBeenLastCalledWith(1, "");
  });

  it("leaves the name alone on Escape, and keeps the transcript open", async () => {
    const onName = vi.fn();
    const onClose = vi.fn();
    render(<TranscriptPane {...pane} onName={onName} onClose={onClose} />);
    await userEvent.click(screen.getAllByRole("button", { name: "Speaker 1" })[0]);
    await userEvent.keyboard("Dana{Escape}");
    expect(onName).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});

describe("Pip's own seat", () => {
  const now = { ...LISTENING, app: "Zoom", seat: "Pip (notetaker)" };

  it("says how to let Pip in until somebody is heard", () => {
    const { rerender } = render(<CallIntro meeting={{ ...CALL, lines: [] }} now={now} onNotes={() => {}} canWrite />);
    expect(screen.getByText("Pip is at the door")).toBeTruthy();
    expect(screen.getByText("Pip (notetaker)")).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    rerender(<CallIntro meeting={CALL} now={now} onNotes={() => {}} canWrite />);
    expect(screen.getByText("Pip is listening")).toBeTruthy();
    expect(screen.queryByRole("listitem")).toBeNull();
  });

  it("offers itself for a link, and takes no for an answer", async () => {
    const onSend = vi.fn();
    const onDismiss = vi.fn();
    render(<CallOffer link={{ service: "Teams", url: "https://teams.live.com/meet/1" }} onSend={onSend} onDismiss={onDismiss} />);
    expect(screen.getByRole("status").textContent).toContain("this Teams call");
    await userEvent.click(screen.getByRole("button", { name: "Send Pip" }));
    await userEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(onSend).toHaveBeenCalledOnce();
    expect(onDismiss).toHaveBeenCalledOnce();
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

  it("doesn't claim to wait while no call app is found", () => {
    render(<ListeningCard onOpen={() => {}} onStop={() => {}} />);
    act(() => listening.set({ ...LISTENING, app: "call" }));
    expect(screen.getByText("This Mac's sound")).toBeTruthy();
    expect(screen.queryByText(/Waiting/)).toBeNull();
  });
});

describe("ListenDialog", () => {
  const props = { open: true, projects: [], projectId: null, onClose: () => {} };

  it("picks the call that is on and starts it", async () => {
    const onStart = vi.fn(async () => {});
    render(<ListenDialog {...props} load={async () => SOURCES} onStart={onStart} />);
    await screen.findByText("Zoom (on a call now)");
    await userEvent.click(screen.getByRole("button", { name: "Start listening" }));
    expect(onStart).toHaveBeenCalledWith({ target: "zoom", mic: null, link: null, project: null });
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
    expect(onStart).toHaveBeenCalledWith({ target: "everything", mic: "off", link: null, project: null });
    expect(screen.getByRole("alert").textContent).toBe("No microphone");
  });

  it("sends Pip to a call by its link, without a microphone to choose", async () => {
    const onStart = vi.fn(async () => {});
    render(<ListenDialog {...props} link={{ service: "Google Meet", url: "https://meet.google.com/abc-defg-hij" }} load={async () => SOURCES} onStart={onStart} />);
    expect(await screen.findByText("Send Pip to the Google Meet call")).toBeTruthy();
    expect(screen.queryByLabelText("Microphone")).toBeNull();
    const open = screen.getByRole("button", { name: "Open Pip's window" }) as HTMLButtonElement;
    await vi.waitFor(() => expect(open.disabled).toBe(false));
    await userEvent.click(open);
    expect(onStart).toHaveBeenCalledWith(expect.objectContaining({ link: "https://meet.google.com/abc-defg-hij" }));
  });

  it("says why this Mac can't listen", async () => {
    render(<ListenDialog {...props} load={async () => ({ ...SOURCES, problem: "Needs macOS 14.4" })} onStart={async () => {}} />);
    expect((await screen.findByRole("alert")).textContent).toBe("Needs macOS 14.4");
    expect(screen.queryByRole("button", { name: "Start listening" })).toBeNull();
  });
});

describe("the models Pip needs first", () => {
  const props = { open: true, projects: [], projectId: null, onClose: () => {}, onStart: async () => {} };
  const show = (models: typeof HERE) => act(() => listenModels.set(models));
  afterEach(() => {
    act(() => listenModels.set(null));
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("asks for them, follows them to the end, and then asks which call", async () => {
    const get = vi.spyOn(api, "listenGetModels").mockResolvedValue();
    const stop = vi.spyOn(api, "listenStopModels").mockResolvedValue();
    render(<ListenDialog {...props} load={async () => ({ ...SOURCES, models: MISSING })} />);
    await screen.findByText("Pip needs two models first");
    expect(screen.queryByRole("button", { name: "Start listening" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Listen without it" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Download 1.1 GB" }));
    expect(get).toHaveBeenCalledOnce();
    show(coming(509_571_040));
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("50");
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(stop).toHaveBeenCalledOnce();
    show({ ...coming(509_571_040), running: false });
    expect(screen.getByRole("button", { name: "Resume" })).toBeTruthy();
    show(HERE);
    expect(screen.getByRole("button", { name: "Start listening" })).toBeTruthy();
  });

  it("doesn't start a call without the model that tells people apart", async () => {
    const models = { ...MISSING, models: [HERE.models[0], MISSING.models[1]] };
    render(<ListenDialog {...props} load={async () => ({ ...SOURCES, models })} />);
    await screen.findByText("Pip needs one more model");
    expect(screen.getByRole("button", { name: "Download 107 MB" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Listen without|Start listening/ })).toBeNull();
  });

  it("says before the call when this build can't tell people apart", async () => {
    const { rerender } = render(<ListenDialog {...props} load={async () => ({ ...SOURCES, models: { ...HERE, models: [HERE.models[0]], tellsApart: false } })} />);
    expect((await screen.findByRole("status")).textContent).toContain("npm run voices:build");
    rerender(<TranscriptPane {...pane} now={{ ...LISTENING, mixedUp: "Pip can't tell the speakers apart on this call: it stopped." }} />);
    expect(screen.getByRole("status").textContent).toContain("can't tell the speakers apart");
  });

  it("shows in the sidebar until they are here, also after a restart", async () => {
    const onListen = vi.fn();
    const get = vi.spyOn(api, "listenGetModels").mockResolvedValue();
    render(<ListenModelsCard onListen={onListen} />);
    show(MISSING);
    expect(screen.queryByRole("status")).toBeNull();
    show(coming(431e6));
    expect(screen.getByText("431 MB of 1.1 GB, under a minute left")).toBeTruthy();
    show({ ...coming(431e6), running: false, error: "Could not reach Hugging Face" });
    expect(screen.getByText("Could not reach Hugging Face")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(get).toHaveBeenCalledOnce();
    show(coming(1e9));
    show(HERE);
    await userEvent.click(screen.getByRole("button", { name: "Listen to a call" }));
    expect(onListen).toHaveBeenCalledOnce();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("stays away once dismissed, until they are downloading again", async () => {
    render(
      <>
        <ListenModelsCard />
        <DownloadBadge onOpen={() => {}} />
      </>,
    );
    show({ ...coming(431e6), running: false });
    expect(screen.getByRole("button", { name: /didn't finish downloading/ })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("button")).toBeNull();
    show(coming(440e6));
    expect(screen.getByRole("button", { name: /38%|39%/ })).toBeTruthy();
  });
});
