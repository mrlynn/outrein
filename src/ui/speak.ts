/**
 * Pip reads replies aloud with the natural voice or the Mac's own (speak.rs). The choices
 * live in this window; the Mac side only gets text, a voice and a speed.
 */
import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type Message, type Voice } from "../api";
import { splitThink } from "../components/MessageBubble";
import { inSentences, plainWords, spokenLead as leadOf } from "./sayable";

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

/** A reply the way a person would read it out, without what the model thought first. */
export const toSay = (markdown: string) => plainWords(splitThink(markdown).visible);

/** A reply as sentences to say one by one. */
export const sentences = (markdown: string, writing = false) => inSentences(splitThink(markdown).visible, writing);

/** The first clause or finished sentence, so Talk can start speaking sooner. */
export const spokenLead = (markdown: string, writing = false) => leadOf(splitThink(markdown).visible, writing);

let speakingId: string | null = null;
let voiceList: Promise<Voice[]> | null = null;

/** Voices, asked once. Each sentence used to wait on this again before Pip could start. */
function voicesHere() {
  voiceList ??= api.speakVoices().catch((e) => {
    voiceList = null;
    throw e;
  });
  return voiceList;
}

/** Tests start from a clean list. */
export function forgetVoices() {
  voiceList = null;
}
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
  const mine = turn;
  starting++;
  try {
    await api.speakStart(id, text, voiceToUse(voices, chosenVoice()), RATES[voicePace()]);
    // A start that finished after stop, or after the wait ran out, must not keep talking.
    if (mine !== turn) void api.speakStop();
  } finally {
    starting--;
  }
}

export const speaker = {
  set: setSpeaking,
  async read(id: string, markdown: string) {
    const mine = ++turn;
    const voices = await voicesHere();
    if (mine !== turn) return;
    await begin(id, toSay(markdown), voices);
  },
  /** Says one sentence as it is, and resolves when the voice is quiet again. */
  async say(id: string, sentence: string) {
    const mine = ++turn;
    const voices = await voicesHere();
    if (mine !== turn) return;
    const over = new Promise<void>((r) => waiting.set(id, r));
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await Promise.race([
        begin(id, sentence, voices),
        new Promise<never>((_, reject) => {
          timer = setTimeout(() => reject(new Error("Pip couldn't start speaking.")), 8000);
        }),
      ]);
    } catch (e) {
      waiting.delete(id);
      speaker.stop();
      throw e;
    } finally {
      if (timer) clearTimeout(timer);
    }
    await over;
  },
  /** Gets a sentence ready to be said right after the current one. */
  async prepare(sentence: string) {
    const voices = await voicesHere();
    await api.speakPrepare(sentence, voiceToUse(voices, chosenVoice()), RATES[voicePace()]);
  },
  /** Loads the voice and the fixed Talk lines, in the voice chosen now. */
  async warm() {
    const voices = await voicesHere();
    await api.speakWarm(voiceToUse(voices, chosenVoice()), RATES[voicePace()]);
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
