/**
 * Pip reads replies aloud with the natural voice or the Mac's own (speak.rs). The choices
 * live in this window; the Mac side only gets text, a voice and a speed.
 */
import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type Message, type Voice } from "../api";
import { splitThink } from "../components/MessageBubble";

const ALOUD_KEY = "outrein.answerAloud";
const VOICE_KEY = "outrein.voice";
const PACE_KEY = "outrein.voicePace";

/** Settings › General: the answer to a dictated question is read aloud. */
export const answerAloud = () => localStorage.getItem(ALOUD_KEY) === "true";
export const setAnswerAloud = (on: boolean) => localStorage.setItem(ALOUD_KEY, String(on));

export type Pace = "slow" | "normal" | "fast";
const RATES: Record<Pace, number> = { slow: 0.42, normal: 0.5, fast: 0.57 };
export function voicePace(): Pace {
  const saved = localStorage.getItem(PACE_KEY);
  return saved === "slow" || saved === "fast" ? saved : "normal";
}
export const setVoicePace = (pace: Pace) => localStorage.setItem(PACE_KEY, pace);

/** The voice the person chose, or null to let Pip take the best one here. */
export const chosenVoice = () => localStorage.getItem(VOICE_KEY);
export function setChosenVoice(id: string | null) {
  if (id) localStorage.setItem(VOICE_KEY, id);
  else localStorage.removeItem(VOICE_KEY);
}

/** Voices for the person's language, the best first. */
export function voicesFor(all: Voice[], language = navigator.language): Voice[] {
  const base = (l: string) => l.toLowerCase().split(/[-_]/)[0];
  const mine = all.filter((v) => base(v.language) === base(language));
  // Someone in London hears a British voice before an American one as good.
  const near = (v: Voice) => (v.language.toLowerCase() === language.toLowerCase() ? 0 : 1);
  const rank = { natural: 0, premium: 1, enhanced: 2, standard: 3 };
  return [...mine].sort((a, b) => rank[a.quality] - rank[b.quality] || near(a) - near(b));
}

/**
 * The voice to use. When nothing better than the standard ones is here, macOS
 * picks (null): it knows which of its many old voices is the usual one.
 */
export function voiceToUse(all: Voice[], chosen: string | null, language?: string): string | null {
  if (chosen && all.some((v) => v.id === chosen)) return chosen;
  const best = voicesFor(all, language)[0];
  return best && best.quality !== "standard" ? best.id : null;
}

/** A reply the way a person would read it out: no symbols, code or addresses. */
export function toSay(markdown: string): string {
  let t = splitThink(markdown).visible;
  t = t.replace(/^ {0,3}(```+|~~~+)[^\n]*\n[\s\S]*?(?:^ {0,3}\1[^\n]*$|$(?![\s\S]))/gm, "\nThe code is on screen.\n");
  t = t.replace(/\$\$[\s\S]*?\$\$/g, "\nThe formula is on screen.\n");
  // A table: a header, a row of dashes, and the rows under it.
  t = t.replace(/^[^\n]*\|[^\n]*\n[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-*:?[ \t]*)+(?:\n[^\n]*\|[^\n]*)*/gm, "\nThe table is on screen.\n");
  const code: string[] = [];
  // Set aside, so stars and underscores in names of things survive.
  t = t.replace(/`([^`\n]+)`/g, (_, c: string) => `\u0000${code.push(c) - 1}\u0000`);
  t = t
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/<?https?:\/\/[^\s>)]+>?/g, "a link")
    .replace(/<\/?[a-z][^>\n]*>/gi, "")
    .replace(/(\*\*|__)(?=\S)([\s\S]*?\S)\1/g, "$2")
    .replace(/(^|[^\w*])[*_](?=\S)([^*_\n]*\S)[*_](?![\w*])/g, "$1$2")
    .replace(/~~([^~\n]+)~~/g, "$1")
    // Bold that isn't closed yet.
    .replace(/\*\*/g, "");
  const lines = t.split("\n").map((line) => {
    const plain = line.replace(/^\s*(?:>\s*)*/, "");
    if (/^\s*(?:[-*_]\s*){3,}$/.test(plain)) return "";
    const said = plain.replace(/^#{1,6}\s+/, "").replace(/^[-*+]\s+(?:\[[ xX]\]\s+)?/, "").trim();
    // Headings and list items have no full stop, and would run into the next line.
    return /[\p{L}\p{N}\u0000)"'”’]$/u.test(said) ? `${said}.` : said;
  });
  return lines
    .filter(Boolean)
    .join("\n")
    .replace(/\u0000(\d+)\u0000/g, (_, i: string) => code[Number(i)]);
}

/** A piece shorter than this is said together with the next one. */
const SHORT = 24;

/**
 * A reply as sentences to say one by one. While it is still being written the
 * last one is left out, so what was handed out never changes afterwards.
 */
export function sentences(markdown: string, writing = false): string[] {
  // Lines with a bar can still turn out to be a table.
  const sure = writing ? markdown.replace(/(?:^|\n)(?:[^\n]*\|[^\n]*\n?)+$/, "\n") : markdown;
  const out: string[] = [];
  for (const line of toSay(sure).split("\n")) {
    let held = "";
    // The first few words go out at once: silence is worse than a short start.
    const enough = () => (out.length ? held.trim().length >= SHORT : /\p{L}{2}/u.test(held));
    for (const part of line.match(/.+?[.!?…]+["'”’)]*(?=\s|$)|.+$/g) ?? []) {
      held += part;
      if (!enough()) continue;
      out.push(held.trim());
      held = "";
    }
    if (held.trim()) out.push(held.trim());
  }
  const said = out.filter((s) => /[\p{L}\p{N}]/u.test(s));
  return writing ? said.slice(0, -1) : said;
}

let speakingId: string | null = null;
let dictated = false;
/** Asked for, and its first event may still be on its way. */
let starting = 0;
/** Counts what was asked for, so a slow start can't follow a stop. */
let turn = 0;
const watchers = new Set<() => void>();
/** Those waiting for the end of what they asked to be said. */
const waiting = new Map<string, () => void>();
const setSpeaking = (id: string | null) => {
  if (speakingId && speakingId !== id) {
    waiting.get(speakingId)?.();
    waiting.delete(speakingId);
  }
  speakingId = id;
  watchers.forEach((w) => w());
};

async function begin(id: string, text: string, voices: Voice[]) {
  starting++;
  try {
    await api.speakStart(id, text, voiceToUse(voices, chosenVoice()), RATES[voicePace()]);
  } finally {
    starting--;
  }
}

export const speaker = {
  set: setSpeaking,
  async read(id: string, markdown: string) {
    const mine = ++turn;
    const voices = await api.speakVoices();
    if (mine !== turn) return;
    await begin(id, toSay(markdown), voices);
  },
  /** Says one sentence as it is, and resolves when the voice is quiet again. */
  async say(id: string, sentence: string) {
    const mine = ++turn;
    const voices = await api.speakVoices();
    if (mine !== turn) return;
    const over = new Promise<void>((r) => waiting.set(id, r));
    try {
      await begin(id, sentence, voices);
    } catch (e) {
      waiting.delete(id);
      throw e;
    }
    await over;
  },
  /** Gets a sentence ready to be said right after the current one. */
  async prepare(sentence: string) {
    const voices = await api.speakVoices();
    await api.speakPrepare(sentence, voiceToUse(voices, chosenVoice()), RATES[voicePace()]);
  },
  stop() {
    turn++;
    if (speakingId || starting) void api.speakStop();
  },
  /** Whether the message being written has dictated words in it. */
  dictated(on: boolean) {
    dictated = on;
  },
};

export const useSpeakingId = () =>
  useSyncExternalStore(
    (w) => {
      watchers.add(w);
      return () => void watchers.delete(w);
    },
    () => speakingId,
  );

/** Follows the app's events. Mounted once, by the app. */
export function useSpeakEvents() {
  useEffect(() => {
    const off = listen<{ id: string } | null>("speak-state", (e) => setSpeaking(e.payload?.id ?? null));
    return () => void off.then((f) => f()).catch(() => {});
  }, []);
}

/**
 * Reads the answer to a dictated question when it is done. Returns what to call
 * as a message is sent. Going to another chat stops the voice.
 */
export function useAnswerAloud({ chat, busy, messages, failed }: { chat: string | null; busy: boolean; messages: Message[]; failed: boolean }): () => void {
  const wanted = useRef(false);
  const was = useRef({ chat, busy });
  useEffect(() => {
    const before = was.current;
    was.current = { chat, busy };
    if (before.chat !== chat) {
      speaker.stop();
      dictated = false;
      // A new chat only gets its id once its first message is sent.
      if (before.chat) wanted.current = false;
      return;
    }
    if (!before.busy || busy || !wanted.current) return;
    wanted.current = false;
    const last = messages[messages.length - 1];
    if (failed || last?.role !== "assistant") return;
    // An answer with nothing to say aloud is no problem to report.
    speaker.read(last.id, last.content).catch(() => {});
  }, [chat, busy, messages, failed]);
  return useCallback(() => {
    speaker.stop();
    wanted.current = dictated && answerAloud();
    dictated = false;
  }, []);
}
