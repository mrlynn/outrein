/**
 * Pip reads aloud, one sentence after the other, and can start while the rest
 * is still being written. The Mac's natural voice speaks when there is one.
 * When it can't, the phone's own voice says the rest.
 */
import { useSyncExternalStore } from "react";
import { inSentences } from "../../../src/ui/sayable";
import type { Entry, Voice as Named } from "../link/link";
import { voice as phone, type Voice } from "./core";

const ALOUD = "outrein.answerAloud";
const VOICE = "outrein.voice";
/** Stands for the phone's own voice, where a Mac's would be named. */
export const OWN = "phone";

/** A dictated question gets its answer read out. Off until the person turns it on. */
export const answersAloud = () => localStorage.getItem(ALOUD) === "true";
export const setAnswersAloud = (on: boolean) => localStorage.setItem(ALOUD, String(on));

export const pickedVoice = () => localStorage.getItem(VOICE);
export const pickVoice = (id: string) => localStorage.setItem(VOICE, id);

/** Which of the Mac's voices to use, or none for the phone's own. */
export function voiceFor(all: Named[], picked: string | null, language = navigator.language): string | null {
  if (picked === OWN) return null;
  if (picked && all.some((v) => v.id === picked)) return picked;
  const base = (l: string) => l.toLowerCase().split(/[-_]/)[0];
  const mine = all.filter((v) => base(v.language) === base(language));
  // Someone in London hears a British voice first.
  return (mine.find((v) => v.language.toLowerCase() === language.toLowerCase()) ?? mine[0])?.id ?? null;
}

/** Longer than this, and the first sound takes too long to make. */
const LONG = 260;

/** A sentence that is too long, cut at a comma or a space. */
export function cut(sentence: string): string[] {
  const out: string[] = [];
  let rest = sentence;
  while (rest.length > LONG) {
    const head = rest.slice(0, LONG);
    const comma = Math.max(head.lastIndexOf(","), head.lastIndexOf(";"), head.lastIndexOf(":"));
    const at = comma > LONG / 3 ? comma + 1 : head.lastIndexOf(" ") > 0 ? head.lastIndexOf(" ") : LONG;
    out.push(rest.slice(0, at).trim());
    rest = rest.slice(at).trim();
  }
  return rest ? [...out, rest] : out;
}

/** What of the answer to the latest question can be said by now. */
export function answerSoFar(entries: Entry[]): string[] {
  let from = entries.length;
  while (from > 0 && entries[from - 1].from !== "person") from--;
  return entries.slice(from).flatMap((e) => (e.from === "pip" ? inSentences(e.text, e.writing) : []));
}

export interface Reading {
  /** The reply that is read, or the chat whose answer is said as it comes. */
  id: string;
  /** Nothing has been heard yet. */
  getting: boolean;
}

export class Mouth {
  private now: Reading | null = null;
  private heard = new Set<() => void>();
  private queue: string[] = [];
  /** How many sentences of the answer are in the queue. */
  private taken = 0;
  private complete = false;
  private more = () => {};
  private turn = 0;
  private count = 0;
  /** The chat that was asked something by voice. */
  private wanted: string | null = null;

  constructor(private voice: Voice) {}

  get = () => this.now;
  subscribe = (f: () => void) => {
    this.heard.add(f);
    return () => void this.heard.delete(f);
  };
  private set(now: Reading | null) {
    this.now = now;
    this.heard.forEach((f) => f());
  }

  /** Reads one reply. */
  read(id: string, text: string, by: string | null) {
    this.stop();
    const all = inSentences(text);
    if (all.length) this.begin(id, all, true, by);
  }

  /** The next answer in this chat is said aloud as it comes. */
  expect(chat: string) {
    this.stop();
    this.wanted = chat;
  }

  expects = (chat: string) => this.wanted === chat;

  /** The answer so far. `complete` when nothing more comes. */
  feed(chat: string, all: string[], complete: boolean, by: string | null) {
    if (this.wanted !== chat) return;
    const fresh = all.slice(this.taken);
    this.taken = Math.max(this.taken, all.length);
    if (this.now) this.add(fresh);
    else if (fresh.length) this.begin(chat, fresh, false, by);
    if (!complete || (!all.length && !this.now)) return;
    this.wanted = null;
    this.complete = true;
    this.more();
  }

  /** Says something of its own in between, such as that Pip waits for a yes. */
  aside(chat: string, words: string, by: string | null) {
    if (this.wanted !== chat) return;
    if (this.now) this.add([words]);
    else this.begin(chat, [words], false, by);
  }

  /** Has the Mac load its voice, so the first sentence is there sooner. */
  warm(by: string | null) {
    if (by) void this.voice.fetch("warm", "Hello.", by).catch(() => {});
  }

  stop() {
    this.wanted = null;
    this.taken = 0;
    if (!this.now) return;
    this.turn++;
    this.more();
    this.set(null);
    void this.voice.quiet().catch(() => {});
  }

  private add(sentences: string[]) {
    this.queue.push(...sentences.flatMap(cut));
    this.more();
  }

  private begin(id: string, sentences: string[], complete: boolean, by: string | null) {
    this.queue = sentences.flatMap(cut);
    this.complete = complete;
    this.set({ id, getting: true });
    void this.run(++this.turn, by);
  }

  private async run(mine: number, by: string | null) {
    const made = new Map<number, { id: string; ready: Promise<boolean> }>();
    const make = (i: number) => {
      if (!by || made.has(i) || i >= this.queue.length) return;
      const id = `s${++this.count}`;
      made.set(i, { id, ready: this.voice.fetch(id, this.queue[i], by).then(() => true, () => false) });
    };
    for (let i = 0; this.turn === mine; i++) {
      while (this.turn === mine && i >= this.queue.length && !this.complete) await new Promise<void>((r) => (this.more = r));
      if (this.turn !== mine || i >= this.queue.length) break;
      make(i);
      // One that comes later is made as soon as it is written.
      this.more = () => make(i + 1);
      const sound = made.get(i);
      if (sound && !(await sound.ready)) by = null;
      if (this.turn !== mine) return;
      make(i + 1);
      if (this.now?.getting) this.set({ ...this.now, getting: false });
      try {
        const played = !!by && !!sound && (await this.voice.play(sound.id).then(() => true, () => false));
        if (this.turn !== mine) return;
        if (!played) await this.voice.speak(this.queue[i], navigator.language);
      } catch {
        // The words are on screen all the same.
        break;
      }
    }
    if (this.turn !== mine) return;
    this.turn++;
    this.wanted = null;
    this.set(null);
    void this.voice.quiet().catch(() => {});
  }
}

export const mouth = new Mouth(phone);
export const useReading = () => useSyncExternalStore(mouth.subscribe, mouth.get);

if (typeof document !== "undefined")
  // Nothing plays while the app is away, so it doesn't start again out of nowhere.
  document.addEventListener("visibilitychange", () => document.visibilityState !== "visible" && mouth.stop());
