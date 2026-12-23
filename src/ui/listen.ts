/**
 * The call Pip is listening to, shared by every screen: it goes on while the
 * person looks at something else, so it lives here rather than in a component.
 */
import { useEffect, useState, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type Listening, type Meeting, type MeetingLine } from "../api";

export interface Levels {
  you: number;
  them: number;
}

const QUIET: Levels = { you: 0, them: 0 };

let now: Listening | null = null;
let levels: Levels = QUIET;
const watchers = new Set<() => void>();
const tell = () => watchers.forEach((w) => w());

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
};

const subscribe = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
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
    ];
    api.listenStatus().then((s) => live && s && listening.set(s)).catch(() => {});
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
    return () => {
      live = false;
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

export const speaker = (line: MeetingLine) => (line.who === "you" ? "You" : "Them");

/** The transcript as text to paste. */
export const transcriptText = (m: Meeting) => m.lines.map((l) => `[${stamp(l.start)}] ${speaker(l)}: ${l.text}`).join("\n");

/** Asks for the notes. How they are laid out goes along with the transcript (listen/meeting.rs), so asking in other words works too. */
export const NOTES_PROMPT = "Write the notes for this call.";
