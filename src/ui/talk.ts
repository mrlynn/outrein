/**
 * A conversation with Pip. It takes turns: the microphone is open, or Pip
 * thinks, or Pip speaks, never two at once, so Pip can't hear himself. The
 * microphone and the voice are the ones dictation and reading aloud use; this
 * only decides whose turn it is.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Message } from "../api";
import { dictation, useMicrophone } from "./dictation";
import { sentences, speaker } from "./speak";
import { describeCall } from "./work";

export type TalkPhase = "opening" | "listening" | "thinking" | "speaking" | "asking" | "muted";

/** Said when Pip needs a yes. The yes itself is a click. */
export const NEEDS_CLICK = "I need a click from you for this one.";
const QUIET = "I stopped listening because it was quiet.";
/** Sound without words this often in a row is no cough: the person can't be made out. */
const MISSES = 3;
const using = (microphone: string | null) => (microphone ? ` I'm using “${microphone}”.` : "");

export interface TalkRun {
  messages: Message[];
  streamingText: string | null;
  streamingThink: string;
  busy: boolean;
  /** Something on screen waits for the person: a permission, a plan or a review. */
  asks: boolean;
  error: string | null;
}

interface Options extends TalkRun {
  on: boolean;
  /** The model that will answer, loaded ahead of the first question. */
  model?: string;
  /** Sends what was said. Resolves when the answer is complete. */
  send: (text: string) => Promise<void>;
  /** Stops an answer that is being written. */
  stop: () => void;
}

/** What Pip is doing between hearing a question and answering it. */
export function doingNow({ messages, streamingText, streamingThink }: Pick<TalkRun, "messages" | "streamingText" | "streamingThink">, writingDown: boolean): string {
  if (writingDown) return "Writing down what you said";
  if (streamingText) return "Finding the words";
  if (streamingThink) return "Thinking it over";
  const turn = messages.slice(lastAsked(messages) + 1);
  const done = new Set(turn.filter((m) => m.role === "tool").map((m) => m.toolCallId));
  const call = turn.flatMap((m) => m.toolCalls ?? []).find((c) => !done.has(c.id));
  if (call) return describeCall(call);
  return done.size ? "Going through what I found" : "Reading your question";
}

const lastAsked = (messages: Message[]) => {
  for (let i = messages.length - 1; i >= 0; i--) if (messages[i].role === "user") return i;
  return -1;
};

export function useTalk({ on, model, messages, streamingText, streamingThink, busy, asks, error, send, stop }: Options) {
  const mic = useMicrophone();
  const [muted, setMuted] = useState(false);
  const [problem, setProblem] = useState<{ text: string; denied?: boolean; failed?: boolean } | null>(null);
  const [heard, setHeard] = useState<string | undefined>();
  const [said, setSaid] = useState<string[]>([]);
  /** The sentence being said, and the next one to say. */
  const [at, setAt] = useState<number | null>(null);
  const [next, setNext] = useState(0);
  const [sending, setSending] = useState(false);
  /** Grows each time the microphone has to open again. */
  const [again, setAgain] = useState(0);
  /** How many times in a row there was sound but no words. */
  const [misses, setMisses] = useState(0);
  const latest = useRef({ messages, send, stop });
  latest.current = { messages, send, stop };

  /** The question whose answer is being said: what came before it, and how many sentences of each message were taken. */
  const asked = useRef<{ before: string | null; taken: number[] } | null>(null);
  const turn = useRef(0);

  const halt = useCallback((why: string, how: { denied?: boolean; failed?: boolean } = {}) => {
    setMuted(true);
    setProblem({ text: why, ...how });
  }, []);

  // A new conversation starts clean, and one that is over leaves nothing open.
  useEffect(() => {
    if (!on) return;
    // The microphone may still be taking dictation for the message box.
    dictation.cancel();
    setMuted(false);
    setProblem(null);
    setMisses(0);
    setHeard(undefined);
    setSaid([]);
    setAt(null);
    setNext(0);
    asked.current = null;
    return () => {
      turn.current++;
      asked.current = null;
      dictation.cancel();
      speaker.stop();
    };
  }, [on]);

  useEffect(() => {
    // It loads while the person talks. If it can't, the question says so.
    if (on && model) api.wakeModel(model).catch(() => {});
  }, [on, model]);

  useEffect(() => {
    // Loads the voice too, with the one sentence that is sure to be needed.
    if (on) speaker.prepare(NEEDS_CLICK).catch(() => {});
  }, [on]);

  const ask = useCallback(async (text: string) => {
    const { messages: now, send: go } = latest.current;
    turn.current++;
    asked.current = { before: now[lastAsked(now)]?.id ?? null, taken: [] };
    setHeard(text);
    setSaid([]);
    setNext(0);
    setProblem(null);
    setMisses(0);
    setSending(true);
    try {
      await go(text);
    } finally {
      setSending(false);
    }
  }, []);

  // Pip starts talking as soon as a sentence is complete, while the rest is written.
  useEffect(() => {
    const a = asked.current;
    if (!on || !a) return;
    const from = lastAsked(messages);
    if (from < 0 || messages[from].id === a.before) return;
    const parts = messages.slice(from + 1).filter((m) => m.role === "assistant").map((m) => sentences(m.content));
    if (streamingText) parts.push(sentences(streamingText, true));
    const fresh = parts.flatMap((p, i) => {
      const had = a.taken[i] ?? 0;
      a.taken[i] = Math.max(had, p.length);
      return p.slice(had);
    });
    if (fresh.length) setSaid((s) => [...s, ...fresh]);
  }, [on, messages, streamingText]);

  useEffect(() => {
    if (on && asks) setSaid((s) => [...s, NEEDS_CLICK]);
  }, [on, asks]);

  useEffect(() => {
    // One from before this conversation is no news.
    if (on && error && asked.current) halt(error, { failed: true });
  }, [on, error, halt]);

  // One sentence after the other.
  useEffect(() => {
    if (!on || at !== null || next >= said.length) return;
    const mine = turn.current;
    setAt(next);
    setNext(next + 1);
    speaker
      .say(`talk-${mine}-${next}`, said[next])
      .catch((e: unknown) => {
        if (turn.current !== mine) return;
        // The words are on screen all the same.
        setNext(Number.MAX_SAFE_INTEGER);
        halt(String(e), { failed: true });
      })
      .finally(() => {
        if (turn.current === mine) setAt(null);
      });
  }, [on, at, next, said, halt]);

  // The one after it is made meanwhile, so there is no gap between them.
  const following = at === null ? undefined : said[at + 1];
  useEffect(() => {
    if (on && following) speaker.prepare(following).catch(() => {});
  }, [on, following]);

  const working = sending || busy;
  const mine = on && !muted && !working && !asks && at === null && next >= said.length;
  useEffect(() => {
    if (!mine) return;
    void dictation.start(
      (text) => void ask(text),
      (end) => {
        if (end.how === "nothing" && end.waited) halt(QUIET + using(end.microphone));
        else if (end.how === "nothing" && misses + 1 >= MISSES)
          halt(`I hear sound but can't make out any words.${using(end.microphone)} Move closer to it, or choose another in System Settings › Sound.`);
        else if (end.how === "nothing") {
          setMisses(misses + 1);
          setAgain((n) => n + 1);
        }
        else if (end.how === "failed") halt(end.why, { failed: true });
        else if (end.how === "denied") halt("macOS doesn't let Outrein use the microphone.", { denied: true });
        else setMuted(true);
      },
    );
  }, [mine, again, misses, ask, halt]);

  const phase: TalkPhase = asks
    ? "asking"
    : at !== null
      ? "speaking"
      : working || mic.now?.phase === "finishing"
        ? "thinking"
        : muted
          ? "muted"
          : mic.now?.phase === "recording"
            ? "listening"
            : "opening";

  return {
    phase,
    doing: doingNow({ messages, streamingText, streamingThink }, !working),
    muted,
    problem,
    /** The last thing it heard had no words in it. */
    missed: misses > 0,
    heard,
    said,
    at: at ?? 0,
    level: mic.level,
    /** macOS is asking about the microphone. */
    permission: mic.now?.phase === "permission",
    mute() {
      if (!muted) dictation.cancel();
      setMuted(!muted);
      setMisses(0);
      setProblem(null);
    },
    /** Pip stops, and it is the person's turn. */
    cutIn() {
      turn.current++;
      asked.current = null;
      speaker.stop();
      if (working) latest.current.stop();
      setAt(null);
      setNext(Number.MAX_SAFE_INTEGER);
    },
  };
}
