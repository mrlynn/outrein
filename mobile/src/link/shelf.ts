import type { Assistant, Entry } from "./link";

export interface ChatLine { id: string; title: string; at: number; busy: boolean }

/** One chat, as the Mac last told it. */
export interface Page {
  id: string;
  title: string;
  madeBy: string;
  assistant?: Assistant | null;
  busy: boolean;
  status: string;
  entries: Entry[];
}

/** A page, and how new its chat was when it was read. */
type Kept = Page & { at: number };

interface Saved { v: 1; mac: string; lines: ChatLine[]; chats: Kept[] }

/** `KEPT` in phone-link/src/proto.rs. */
const ROOM = 12;
const PAUSE = 1500;

/** The most recent chats, kept on the phone to read while the Mac is away. */
export class Shelf {
  private chats = new Map<string, Kept>();
  private lines: ChatLine[] = [];
  private mac = "";
  private timer = 0;
  private last: Promise<unknown> = Promise.resolve();

  constructor(private write: (text: string | null) => Promise<unknown>) {}

  /** What the last launch left, if it is of this Mac. Gives back the list of chats. */
  fill(text: string | null | undefined, mac: string): ChatLine[] {
    this.mac = mac;
    try {
      const old: Saved | null = JSON.parse(text ?? "null");
      if (old?.v !== 1 || old.mac !== mac) return [];
      this.lines = old.lines;
      this.chats = new Map(old.chats.map((c) => [c.id, c]));
    } catch {
      // Cut short, or from another version. The Mac tells it again.
    }
    return this.lines;
  }

  get(id: string): Page | undefined {
    return this.chats.get(id);
  }

  put(page: Page) {
    const at = this.lines.find((l) => l.id === page.id)?.at ?? 0;
    this.chats.set(page.id, { ...page, at });
    this.save();
  }

  /** The Mac's own list. Chats it no longer has, or that are too old, go. */
  list(mac: string, lines: ChatLine[]) {
    this.mac = mac;
    this.lines = lines;
    const recent = new Set(lines.slice(0, ROOM).map((l) => l.id));
    for (const id of this.chats.keys()) if (!recent.has(id)) this.chats.delete(id);
    this.save();
  }

  /** Recent chats that aren't here yet, or have moved on. One that Pip is writing in can wait. */
  wanted(): ChatLine[] {
    return this.lines.slice(0, ROOM).filter((l) => {
      const kept = this.chats.get(l.id);
      return !l.busy && (!kept || kept.busy || kept.at !== l.at);
    });
  }

  clear() {
    clearTimeout(this.timer);
    this.timer = 0;
    this.chats.clear();
    this.lines = [];
    this.store(null);
  }

  private save() {
    // Not started over each time, or a long reply would never be saved.
    this.timer ||= window.setTimeout(() => this.flush(), PAUSE);
  }

  /** Writes now what is still to be written. */
  flush() {
    if (!this.timer) return;
    clearTimeout(this.timer);
    this.timer = 0;
    const saved: Saved = { v: 1, mac: this.mac, lines: this.lines, chats: [...this.chats.values()] };
    this.store(JSON.stringify(saved));
  }

  /** One after the other, so an older one never lands last. */
  private store(text: string | null) {
    this.last = this.last.then(() => this.write(text)).catch(() => {});
  }
}

/** Entries as they read when nothing is going on: no reply is being written, and no step runs or waits. */
export function atRest(entries: Entry[]): Entry[] {
  return entries.map((e) => {
    if (e.from === "pip" && e.writing) return { ...e, writing: false };
    if (e.from !== "work") return e;
    return { ...e, steps: e.steps.map((s) => (s.state === "running" || s.state === "waiting" ? { ...s, state: "unfinished" as const } : s)) };
  });
}
