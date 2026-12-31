/**
 * Dictation into the message box. The Mac side records and writes
 * (listen/dictate.rs); this keeps what every part of the window shows, and
 * hands the words to the box that asked for them and to no other.
 */
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type Dictation, type DictationEnd } from "../api";

const ON_KEY = "outrein.dictation";
export const DICTATION_EVENT = "outrein-dictation";

/** Settings › General › Dictation. Off until the person turns it on. */
export const dictationEnabled = () => localStorage.getItem(ON_KEY) === "true";

export function setDictationEnabled(on: boolean) {
  localStorage.setItem(ON_KEY, String(on));
  window.dispatchEvent(new Event(DICTATION_EVENT));
}

function useEnabled(): boolean {
  return useSyncExternalStore(
    (w) => {
      window.addEventListener(DICTATION_EVENT, w);
      return () => window.removeEventListener(DICTATION_EVENT, w);
    },
    dictationEnabled,
  );
}

/** Something to tell the person once it is over. */
export interface DictationNote {
  text: string;
  problem: boolean;
  /** macOS keeps the microphone from Outrein. */
  denied?: boolean;
}

interface Store {
  now: Dictation | null;
  level: number;
  note: DictationNote | null;
}

let store: Store = { now: null, level: 0, note: null };
const watchers = new Set<() => void>();
const change = (next: Partial<Store>) => {
  store = { ...store, ...next };
  watchers.forEach((w) => w());
};
const subscribe = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};

/** The box the running dictation belongs to. Replaced or null, its words are dropped. */
let owner: Owner | null = null;
/** Talk with Pip: the person started speaking over him. */
let onBarge: (() => void) | null = null;
/** Possible speech: duck, or restore after a false alarm. */
let onDuck: ((ducked: boolean) => void) | null = null;

interface Owner {
  /** Null until the Mac side has answered. */
  id: number | null;
  take: (text: string) => void;
  /** Hears about every other ending itself, instead of the message box. */
  over?: (end: Exclude<DictationEnd, { how: "text" }>) => void;
}

export const dictation = {
  get: () => store,
  /** What the Mac side said. Also used by tests and the preview. */
  set: (now: Dictation | null) => change(now?.phase === "recording" ? { now } : { now, level: 0 }),
  setLevel: (level: number) => change({ level }),
  note: (note: DictationNote | null) => change({ note }),
  ended(end: DictationEnd) {
    // One that was given up earlier still reports back.
    if (!owner || owner.id !== end.id) return;
    const { take, over } = owner;
    owner = null;
    if (over && end.how !== "text") return over(end);
    if (end.how === "text") {
      take(end.text);
      if (end.note) change({ note: { text: end.note, problem: false } });
    } else if (end.how === "failed") {
      change({ note: { text: end.why, problem: true } });
    } else if (end.how === "denied") {
      change({ note: { text: "macOS doesn't let Outrein use the microphone.", problem: true, denied: true } });
    }
  },
  barge(fn: (() => void) | null) {
    onBarge = fn;
  },
  cutIn() {
    onBarge?.();
  },
  ducking(fn: ((ducked: boolean) => void) | null) {
    onDuck = fn;
  },
  duck(on: boolean) {
    onDuck?.(on);
  },
  /** With `over` it is hands free: a pause ends it. `barge` keeps listening while Pip speaks. */
  async start(take: Owner["take"], over?: Owner["over"], barge = false) {
    if (owner) return;
    const mine: Owner = { id: null, take, over };
    owner = mine;
    change({ note: null });
    try {
      const now = await api.dictateStart(!!over, barge);
      // Given up while it was starting.
      if ((owner as Owner | null) !== mine) {
        void api.dictateCancel();
        return;
      }
      mine.id = now.id;
      // Its first event can come before this answer, and then knows more.
      if (store.now?.id !== now.id) change({ now });
    } catch (e) {
      if ((owner as Owner | null) !== mine) return;
      owner = null;
      change({ now: null, ...(over ? {} : { note: { text: String(e), problem: true } }) });
      over?.({ id: 0, how: "failed", why: String(e) });
    }
  },
  done: () => void api.dictateDone(),
  /** Throws it away. `why` is said when the person didn't ask for that. */
  cancel(why?: string) {
    if (!owner) return;
    owner = null;
    change({ now: null, level: 0, ...(why ? { note: { text: why, problem: false } } : {}) });
    void api.dictateCancel();
  },
};

/** Follows the app's events. Mounted once, by the app. */
export function useDictationEvents() {
  useEffect(() => {
    const offs = [
      listen<Dictation | null>("dictation-state", (e) => {
        // The state of one that was given up is nobody's business any more.
        if (e.payload && !owner) return;
        dictation.set(e.payload);
      }),
      listen<number>("dictation-level", (e) => dictation.setLevel(e.payload)),
      listen<DictationEnd>("dictation-ended", (e) => dictation.ended(e.payload)),
      listen<number>("dictation-barge", () => dictation.cutIn()),
      listen<number>("dictation-duck", () => dictation.duck(true)),
      listen<number>("dictation-unduck", () => dictation.duck(false)),
    ];
    return () => offs.forEach((o) => void o.then((f) => f()).catch(() => {}));
  }, []);
}

/** The microphone as it is now, for a conversation. */
export const useMicrophone = () => useSyncExternalStore(subscribe, dictation.get);

export const SWITCHED = "Dictation was thrown away because you went somewhere else.";

/**
 * Dictation for one message box. `origin` names the chat it is for: when that
 * changes, or the box goes away, what was being said is thrown away and the
 * next box says so. It never lands in another chat.
 */
export function useDictation(origin: string | undefined, take: (text: string) => void) {
  const state = useSyncExternalStore(subscribe, dictation.get);
  const on = useEnabled() && origin !== undefined;
  const [problem, setProblem] = useState<string | null | undefined>(undefined);
  const takeRef = useRef(take);
  takeRef.current = take;
  useEffect(() => {
    if (!on) return;
    let live = true;
    api.dictateProblem().then((p) => live && setProblem(p)).catch(() => {});
    return () => {
      live = false;
    };
  }, [on]);
  useEffect(() => {
    if (origin === undefined) return;
    return () => dictation.cancel(SWITCHED);
  }, [origin]);
  // Turned off halfway.
  useEffect(() => {
    if (!on && origin !== undefined) dictation.cancel();
  }, [on, origin]);
  return {
    /** The microphone button belongs here. */
    offered: on && problem === null,
    /** Nothing can be sent until it is over. */
    active: on && state.now !== null,
    now: on ? state.now : null,
    level: state.level,
    note: origin !== undefined ? state.note : null,
    start: () => void dictation.start((text) => takeRef.current(text)),
  };
}

/** Where dictated words go: the place the caret was, or the end when the text has changed since. */
export function placeWords(now: string, text: string, was: { value: string; start: number; end: number }) {
  const [start, end] = now === was.value ? [was.start, was.end] : [now.length, now.length];
  const before = now.slice(0, start);
  const after = now.slice(end);
  const lead = before && !/\s$/.test(before) ? " " : "";
  const trail = after && !/^[\s.,;:!?)]/.test(after) ? " " : "";
  return { start, end, insert: `${lead}${text}${trail}` };
}
