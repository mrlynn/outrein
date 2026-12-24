/**
 * The call Pip is listening to, shared by every screen: it goes on while the
 * person looks at something else, so it lives here rather than in a component.
 */
import { useEffect, useState, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type Listening, type ListenModels, type Meeting, type MeetingLine } from "../api";
import { listenModels } from "./listenModels";

export interface Levels {
  you: number;
  them: number;
}

const QUIET: Levels = { you: 0, them: 0 };

let now: Listening | null = null;
let levels: Levels = QUIET;
const watchers = new Set<() => void>();
const tell = () => watchers.forEach((w) => w());

const subscribe = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};

export const listening = {
  get: () => now,
  set(next: Listening | null) {
    now = next;
    if (next?.phase !== "listening") levels = QUIET;
    tell();
  },
  setLevels(next: Levels) {
    levels = next;
    tell();
  },
  subscribe,
};

export const useListening = () => useSyncExternalStore(subscribe, () => now);
export const useLevels = () => useSyncExternalStore(subscribe, () => levels);

/** How a call ended, as the app says it. */
export interface ListenEnd {
  conversationId: string;
  error: string | null;
  /** Nothing was written down, so its chat is gone again. */
  removed: boolean;
}

/** Follows the app's events. Mounted once, by the app. */
export function useListenEvents(onEnd: (end: ListenEnd) => void) {
  useEffect(() => {
    let live = true;
    const offs = [
      listen<Listening | null>("listen-state", (e) => listening.set(e.payload)),
      listen<Levels>("listen-level", (e) => listening.setLevels(e.payload)),
      listen<ListenEnd>("listen-ended", (e) => onEnd(e.payload)),
      listen<ListenModels>("listen-models", (e) => listenModels.set(e.payload)),
    ];
    api.listenStatus().then((s) => live && s && listening.set(s)).catch(() => {});
    api.listenModels().then((m) => live && listenModels.set(m)).catch(() => {});
    return () => {
      live = false;
      offs.forEach((o) => o.then((f) => f()).catch(() => {}));
    };
    // onEnd is read through a ref by the caller, so it never changes.
  }, [onEnd]);
}

/** Lines in the order they were said; a long one can arrive after a shorter, later one. */
export function withLine(lines: MeetingLine[], line: MeetingLine): MeetingLine[] {
  if (lines.some((l) => l.start === line.start && l.who === line.who && l.text === line.text)) return lines;
  let at = lines.length;
  while (at > 0 && lines[at - 1].start > line.start) at--;
  return [...lines.slice(0, at), line, ...lines.slice(at)];
}

const named = new Set<(chat: string, names: Meeting["names"]) => void>();

/** Says who a speaker is, on every line of the call. An empty name takes it back. */
export async function nameSpeaker(chat: string, speaker: number, name: string): Promise<void> {
  await api.listenNameSpeaker(chat, speaker, name);
  const names = (await api.getMeeting(chat))?.names;
  if (names) named.forEach((tell) => tell(chat, names));
}

/** The call written down in this chat, growing while it goes on. */
export function useMeeting(chat: string | null): Meeting | null {
  const [meeting, setMeeting] = useState<Meeting | null>(null);
  useEffect(() => {
    if (!chat) return;
    let live = true;
    // Lines that land while the saved ones are being read.
    let early: MeetingLine[] = [];
    let read = false;
    const load = () =>
      api
        .getMeeting(chat)
        .then((m) => {
          if (!live) return;
          read = true;
          setMeeting(m && { ...m, lines: early.reduce(withLine, m.lines) });
        })
        .catch(() => {});
    const offs = [
      listen<{ conversationId: string; line: MeetingLine }>("listen-line", ({ payload }) => {
        if (payload.conversationId !== chat) return;
        if (!read) early = [...early, payload.line];
        setMeeting((m) => (m?.conversationId === chat ? { ...m, lines: withLine(m.lines, payload.line) } : m));
      }),
      listen<ListenEnd>("listen-ended", ({ payload }) => {
        if (payload.conversationId === chat) void load();
      }),
    ];
    void load();
    const renamed = (id: string, names: Meeting["names"]) => {
      if (id === chat) setMeeting((m) => m && { ...m, names });
    };
    named.add(renamed);
    return () => {
      live = false;
      named.delete(renamed);
      offs.forEach((o) => o.then((f) => f()).catch(() => {}));
    };
  }, [chat]);
  return meeting?.conversationId === chat ? meeting : null;
}

/** "12:41", or "1:02:09" past an hour. */
export function stamp(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return `${h ? `${h}:` : ""}${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

/** The running time of a call, once a second. */
export function useClock(since: number | null): string {
  const [, tick] = useState(0);
  useEffect(() => {
    if (since === null) return;
    const id = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(id);
  }, [since]);
  return stamp(since === null ? 0 : (Date.now() - since) / 1000);
}

/**
 * What people on a call are called: by name once the person has said it, or
 * "Speaker 1" and so on. One other person is just "Them". The model reads the
 * same (Labels in listen/mod.rs).
 */
export function labels(m: Pick<Meeting, "lines" | "names">): (line: MeetingLine) => string {
  const several = new Set(m.lines.map((l) => l.speaker).filter((s) => s !== null)).size > 1;
  return (l) => {
    if (l.who === "you") return "You";
    if (l.speaker === null) return "Them";
    return m.names[l.speaker] ?? (several ? `Speaker ${l.speaker}` : "Them");
  };
}

/** The transcript as text to paste. */
export function transcriptText(m: Meeting): string {
  const label = labels(m);
  return m.lines.map((l) => `[${stamp(l.start)}] ${label(l)}: ${l.text}`).join("\n");
}

/** Asks for the notes. How they are laid out goes along with the transcript (listen/meeting.rs), so asking in other words works too. */
export const NOTES_PROMPT = "Write the notes for this call.";
