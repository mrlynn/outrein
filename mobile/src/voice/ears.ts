/**
 * Dictation. The words show while they are said, and go to the box that asked
 * when the person is done. Nothing is sent by itself.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { mouth } from "./mouth";
import { voice as phone, type Voice } from "./core";

/** It ends by itself after this long, and keeps what was said. As on the Mac. */
export const LONGEST = 120;

export interface Ears {
  /** `opening` may be the phone asking whether Outrein may listen. */
  phase: "opening" | "listening" | "finishing";
  words: string;
  /** How loud it is, from 0 to 1. */
  level: number;
  seconds: number;
}

/** Something to tell once it is over. `settings` can fix it in the phone's settings. */
export interface Trouble { text: string; settings: boolean }

const SETTINGS = "settings:";
const trouble = (e: unknown): Trouble => {
  const text = String(e);
  return text.startsWith(SETTINGS) ? { text: text.slice(SETTINGS.length), settings: true } : { text, settings: false };
};

/** What was typed, and then what was said. */
export const after = (typed: string, said: string) => (typed.trim() && said ? `${typed.trimEnd()} ${said}` : typed.trim() ? typed : said);

export function useEars(voice: Voice = phone) {
  const [can, setCan] = useState(false);
  const [now, setNow] = useState<Ears | null>(null);
  const [problem, setProblem] = useState<Trouble | null>(null);
  /** Which dictation this is. One that was given up may still answer. */
  const turn = useRef(0);
  const open = useRef(false);
  const latest = useRef("");
  /** Takes the words when it ends without the person saying so. */
  const keep = useRef<(words: string) => void>(() => {});

  useEffect(() => {
    let here = true;
    voice.can().then((yes) => here && setCan(yes), () => {});
    return () => void (here = false);
  }, [voice]);

  /** Ends it. Gives back the words, or nothing when it was given up meanwhile. */
  const done = useCallback(async (): Promise<string | null> => {
    if (!open.current) return null;
    open.current = false;
    const mine = turn.current;
    setNow((n) => n && { ...n, phase: "finishing", level: 0 });
    const words = await voice.done().catch(() => latest.current);
    if (turn.current !== mine) return null;
    turn.current++;
    setNow(null);
    return words || latest.current;
  }, [voice]);

  const cancel = useCallback(() => {
    if (turn.current % 2 === 0) return;
    turn.current++;
    open.current = false;
    setNow(null);
    void voice.cancel().catch(() => {});
  }, [voice]);

  useEffect(() => {
    const off = voice.hear((h) => {
      if (!open.current) return;
      if (h.is === "level") setNow((n) => n && { ...n, level: h.level });
      else if (h.is === "words") {
        latest.current = h.text;
        setNow((n) => n && { ...n, words: h.text });
      } else {
        if (h.why) setProblem(trouble(h.why));
        void done().then((words) => words && keep.current(words));
      }
    });
    return () => {
      void off.then((f) => typeof f === "function" && f());
      cancel();
    };
  }, [voice, cancel, done]);

  /** `take` gets the words when it ends by itself: a call comes in, the time is up, or the app goes away. False when it couldn't. */
  const start = useCallback(async (take: (words: string) => void): Promise<boolean> => {
    // Odd while one is under way.
    if (turn.current % 2) return true;
    const mine = ++turn.current;
    keep.current = take;
    latest.current = "";
    setProblem(null);
    setNow({ phase: "opening", words: "", level: 0, seconds: 0 });
    mouth.stop();
    try {
      await voice.listen();
      if (turn.current !== mine) {
        void voice.cancel().catch(() => {});
        return false;
      }
      open.current = true;
      setNow((n) => n && { ...n, phase: "listening" });
      return true;
    } catch (e) {
      if (turn.current !== mine) return false;
      turn.current++;
      setNow(null);
      setProblem(trouble(e));
      return false;
    }
  }, [voice]);

  const listening = now?.phase === "listening";
  useEffect(() => {
    if (!listening) return;
    const end = () => void done().then((words) => words && keep.current(words));
    const began = Date.now();
    const clock = window.setInterval(() => {
      const seconds = Math.floor((Date.now() - began) / 1000);
      setNow((n) => n && { ...n, seconds });
      if (seconds >= LONGEST) end();
    }, 1000);
    const away = () => document.visibilityState !== "visible" && end();
    document.addEventListener("visibilitychange", away);
    return () => {
      clearInterval(clock);
      document.removeEventListener("visibilitychange", away);
    };
  }, [listening, done]);

  return { can, now, problem, start, done, cancel, clear: () => setProblem(null) };
}
