/**
 * A conversation with Pip. Whose turn it is lives in talkTurn.ts. With cut-in
 * on, the microphone stays open while he speaks, with echo cancellation, so
 * he doesn't hear himself. Click and Space still interrupt. A voice never
 * answers a permission.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Message } from "../api";
import { dictation, useMicrophone } from "./dictation";
import { sentences, speaker } from "./speak";
import { talkBargeEnabled, talkBargeSensitivity } from "./talkBarge";
import { emptyCutIn, spokenReply, usableWords } from "./talkCutIn";
import { bargeCutsIn, micOpen, phaseOf, type TalkPhase, type Turn } from "./talkTurn";
import { describeCall } from "./work";

export type { TalkPhase };

/** Said when Pip needs a yes. The yes itself is a click. */
export const NEEDS_CLICK = "I need a click from you for this one.";
const QUIET = "I stopped listening because it was quiet.";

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
  /** The chat this conversation is in, so a cut-in can keep the spoken reply. */
  chat?: string | null;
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

export function useTalk({ on, model, messages, streamingText, streamingThink, busy, asks, error, send, stop, chat }: Options) {
  const mic = useMicrophone();
  const [muted, setMuted] = useState(false);
  const [problem, setProblem] = useState<{ text: string; denied?: boolean; failed?: boolean } | null>(null);
  const [heard, setHeard] = useState<string | undefined>();
  const [said, setSaid] = useState<string[]>([]);
  /** The sentence being said, and the next one to say. */
  const [at, setAt] = useState<number | null>(null);
  const [next, setNext] = useState(0);
  const [sending, setSending] = useState(false);
  /** This Mac can cancel the echo of Pip's voice. */
  const [echo, setEcho] = useState(false);
  /** Grows each time the microphone has to open again. */
  const [again, setAgain] = useState(0);
  const latest = useRef({ messages, send, stop, busy, chat });
  latest.current = { messages, send, stop, busy, chat };
  const [ducked, setDucked] = useState(false);
  const cut = useRef(false);
  const spoken = useRef("");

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

  useEffect(() => {
    if (!on) return;
    let live = true;
    api.dictateBargeReady().then((yes) => live && setEcho(yes)).catch(() => live && setEcho(false));
    return () => {
      live = false;
    };
  }, [on]);

  const ask = useCallback(async (text: string) => {
    const started = cut.current;
    cut.current = false;
    // The cancelled reply may still be winding down. Sending while busy drops the words.
    for (let i = 0; i < 80 && latest.current.busy; i++) {
      await new Promise((r) => setTimeout(r, 50));
    }
    const { messages: now, send: go, chat: id } = latest.current;
    if (started && id && spoken.current) {
      const last = [...now].reverse().find((m) => m.role === "assistant");
      if (last) {
        try {
          await api.talkKeepSpoken(id, last.id, spoken.current);
        } catch {
          /* The reply on screen is still the conversation. */
        }
      }
    }
    if (started && !usableWords(text)) {
      const next = emptyCutIn();
      setHeard(undefined);
      setSaid([next.say]);
      setNext(0);
      setAt(null);
      setProblem(null);
      // The microphone already closed at the end of that turn. Open it again
      // after the short reply, the same way a cough does.
      setAgain((n) => n + 1);
      return;
    }
    turn.current++;
    asked.current = { before: now[lastAsked(now)]?.id ?? null, taken: [] };
    setHeard(text);
    setSaid([]);
    setNext(0);
    setProblem(null);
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
        halt(e instanceof Error ? e.message : String(e), { failed: true });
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
  const speaking = at !== null;
  const pending = next < said.length;
  const barge = talkBargeEnabled() && echo;
  const state: Turn = { on, muted, asks, working, speaking, pending, barge };
  const mine = micOpen(state);
  useEffect(() => {
    if (!on) return;
    void api.dictatePipTalking(barge && (speaking || pending) && !asks && !muted).catch(() => {});
  }, [on, barge, speaking, pending, asks, muted]);
  const cutIn = useCallback(() => {
    turn.current++;
    asked.current = null;
    speaker.stop();
    if (working) latest.current.stop();
    spoken.current = spokenReply(said, at);
    cut.current = true;
    setDucked(false);
    setAt(null);
    setNext(Number.MAX_SAFE_INTEGER);
  }, [working, said, at]);
  const haltTalk = useRef(cutIn);
  haltTalk.current = cutIn;
  const turnNow = useRef(state);
  turnNow.current = state;
  useEffect(() => {
    dictation.barge(() => {
      if (bargeCutsIn(turnNow.current)) haltTalk.current();
    });
    dictation.ducking((on) => setDucked(on));
    return () => {
      dictation.barge(null);
      dictation.ducking(null);
    };
  }, []);
  useEffect(() => {
    if (!on) return;
    void api.dictateCutInSensitivity(talkBargeSensitivity()).catch(() => {});
    const sync = () => void api.dictateCutInSensitivity(talkBargeSensitivity()).catch(() => {});
    window.addEventListener("outrein-talk-barge", sync);
    return () => window.removeEventListener("outrein-talk-barge", sync);
  }, [on]);
  useEffect(() => {
    if (!mine) {
      // A permission or mute must close a microphone that stayed open for cut-in.
      // Thinking is left alone: that dictation already ended at the pause.
      if ((asks || muted) && dictation.get().now) dictation.cancel();
      return;
    }
    void dictation.start(
      (text) => void ask(text),
      (end) => {
        if (end.how === "nothing" && cut.current) {
          void ask("");
        } else if (end.how === "nothing" && !end.waited) setAgain((n) => n + 1);
        else if (end.how === "nothing") halt(QUIET);
        else if (end.how === "failed") {
          // Cut-in could not open. Fall back to taking turns, and let the reply speak.
          if (barge && turnNow.current.speaking) {
            setEcho(false);
            return;
          }
          // A cut-in that the recognizer could not write down must not end Talk.
          if (cut.current) {
            void ask("");
            return;
          }
          halt(end.why, { failed: true });
        }
        else if (end.how === "denied") halt("macOS doesn't let Outrein use the microphone.", { denied: true });
        else setMuted(true);
      },
      barge,
    );
  }, [mine, again, ask, halt, barge, asks, muted]);

  const phase: TalkPhase = phaseOf({
    ...state,
    recording: mic.now?.phase === "recording",
    finishing: mic.now?.phase === "finishing",
  });

  return {
    phase,
    doing: doingNow({ messages, streamingText, streamingThink }, !working),
    muted,
    problem,
    heard,
    said,
    at: at ?? 0,
    level: mic.level,
    /** The microphone is open while Pip speaks, waiting for a cut-in. */
    hearing: barge && (speaking || pending) && !asks && !muted,
    ducked: ducked && barge && (speaking || pending) && !asks && !muted,
    /** macOS is asking about the microphone. */
    permission: mic.now?.phase === "permission",
    mute() {
      if (!muted) dictation.cancel();
      setMuted(!muted);
      setProblem(null);
    },
    /** Pip stops, and it is the person's turn. */
    cutIn,
  };
}
