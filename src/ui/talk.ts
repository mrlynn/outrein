/**
 * A conversation with Pip. Whose turn it is lives in talkTurn.ts. With cut-in
 * on, the microphone stays open while he speaks, with echo cancellation, so
 * he doesn't hear himself. Click and Space still interrupt. A voice never
 * answers a permission.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Message } from "../api";
import { dictation, useMicrophone } from "./dictation";
import { sentences, speaker, spokenLead } from "./speak";
import { talkBargeEnabled, talkBargeSensitivity } from "./talkBarge";
import { emptyCutIn, spokenReply, usableWords } from "./talkCutIn";
import { bargeCutsIn, micOpen, phaseOf, type TalkPhase, type Turn } from "./talkTurn";
import { hear, emptyStage, interrupt, workDone, type Stage } from "./talkStage";
import { CANNED_CHAT, nextAck, routeFromModel, routeSpoken } from "./talkRoute";
import { talkTwoStageWanted, talkVoiceChoice } from "./talkVoice";
import { describeCall } from "./work";
import { talkTimingShown, type TalkTiming } from "./talkTiming";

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
  /** The chat Talk is in, once it has one. */
  chatId?: string | null;
  /** The same chat, under the name cut-in uses to keep the spoken reply. */
  chat?: string | null;
  /** Makes a chat if the first spoken words need one. */
  ensureChat?: () => Promise<string | null>;
  /** Reloads the chat after a voice-stage reply was saved. */
  onSaved?: () => void;
  /** Size of the chat model, so Auto can tell whether both fit. */
  mainBytes?: number;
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

export function useTalk({ on, model, messages, streamingText, streamingThink, busy, asks, error, send, stop, chatId, chat, ensureChat, onSaved, mainBytes }: Options) {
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
  const latest = useRef({ messages, send, stop, busy, chatId: chatId ?? chat ?? null, ensureChat, onSaved });
  latest.current = { messages, send, stop, busy, chatId: chatId ?? chat ?? null, ensureChat, onSaved };
  const stage = useRef<Stage>(emptyStage());
  const [twoStage, setTwoStage] = useState(false);
  const [voiceModel, setVoiceModel] = useState(false);
  const twoStageNow = useRef(false);
  const voiceModelNow = useRef(false);
  twoStageNow.current = twoStage;
  voiceModelNow.current = voiceModel;
  const workBusy = useRef(false);
  /** Voice-stage lines are said from the stream, not from the saved chat. */
  const localSay = useRef(false);
  const askRef = useRef<(text: string) => Promise<void>>(async () => {});
  const [ducked, setDucked] = useState(false);
  const [timing, setTiming] = useState<TalkTiming | null>(null);
  const cut = useRef(false);
  const spoken = useRef("");
  const stoppedOnCut = useRef(false);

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
    stage.current = emptyStage();
    workBusy.current = false;
    cut.current = false;
    spoken.current = "";
    stoppedOnCut.current = false;
    setDucked(false);
    return () => {
      turn.current++;
      asked.current = null;
      dictation.cancel();
      speaker.stop();
      void api.talkVoiceClose().catch(() => {});
    };
  }, [on]);

  useEffect(() => {
    if (!on || !talkTwoStageWanted()) {
      setTwoStage(false);
      setVoiceModel(false);
      return;
    }
    let live = true;
    const start = async () => {
      try {
        const choice = talkVoiceChoice();
        let status = await api.talkVoiceStatus(mainBytes, choice);
        if (!live) return;
        if (status.degrade) {
          setTwoStage(true);
          setVoiceModel(false);
          return;
        }
        if (!status.ready) {
          await api.talkVoiceGet(choice).catch(() => {});
          status = await api.talkVoiceStatus(mainBytes, choice);
        }
        if (!live) return;
        if (status.ready && status.together) {
          await api.talkVoiceOpen(choice);
          if (!live) return;
          setVoiceModel(true);
          setTwoStage(true);
        } else {
          setTwoStage(true);
          setVoiceModel(false);
        }
      } catch {
        if (live) {
          setTwoStage(false);
          setVoiceModel(false);
        }
      }
    };
    void start();
    return () => {
      live = false;
    };
  }, [on, mainBytes]);

  useEffect(() => {
    // It loads while the person talks. If it can't, the question says so.
    if (on && model) api.wakeModel(model).catch(() => {});
  }, [on, model]);

  useEffect(() => {
    // Loads the voice, and the fixed lines, so an acknowledgement can start at once.
    if (on) {
      speaker.warm().catch(() => {});
      speaker.prepare(NEEDS_CLICK).catch(() => {});
    }
  }, [on]);

  useEffect(() => {
    if (!on) return;
    let live = true;
    api.dictateBargeReady().then((yes) => live && setEcho(yes)).catch(() => live && setEcho(false));
    return () => {
      live = false;
    };
  }, [on]);

  const speakNow = useCallback((lines: string[]) => {
    asked.current = { before: latest.current.messages[lastAsked(latest.current.messages)]?.id ?? null, taken: [] };
    setSaid(lines);
    setNext(0);
  }, []);

  const ask = useCallback(async (text: string) => {
    const started = cut.current;
    const waited = stoppedOnCut.current;
    cut.current = false;
    stoppedOnCut.current = false;
    // The cancelled reply may still be winding down. Sending while busy drops the words.
    // Two-stage work that kept running is left alone, so the next words can be heard.
    if (waited) {
      for (let i = 0; i < 80 && latest.current.busy; i++) {
        await new Promise((r) => setTimeout(r, 50));
      }
    }
    const { messages: now, send: go, chatId: id, ensureChat: ensure, onSaved: saved } = latest.current;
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
      const sorry = emptyCutIn();
      setHeard(undefined);
      setSaid([sorry.say]);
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

    if (twoStageNow.current) {
      const voice = voiceModelNow.current;
      let route = routeSpoken(text);
      if (route === "unsure" && voice) {
        try {
          route = routeFromModel(await api.talkVoiceRoute(text));
        } catch {
          route = "work";
        }
      } else if (route === "unsure") route = "work";
      void api.talkTimingRoute?.(route)?.catch(() => {});
      const next = hear(stage.current, text, route, asks);
      stage.current = next.stage;
      if (next.action.type === "ignore") return;
      if (next.action.type === "stop") {
        latest.current.stop();
        workBusy.current = false;
        speakNow([next.action.say]);
        return;
      }
      if (next.action.type === "queue") {
        speakNow([next.action.say]);
        return;
      }
      if (next.action.type === "chat") {
        setSending(true);
        localSay.current = voice;
        try {
          if (voice) {
            const chat = id ?? (await ensure?.()) ?? null;
            let replyText = "";
            const reply = await api.talkVoiceReply(chat, next.action.text, "chat", (e) => {
              replyText += e.text;
              const parts = spokenLead(replyText, true);
              if (parts.length) {
                setSaid((prev) =>
                  parts.length >= prev.length && prev.every((p, i) => parts[i] === p) ? parts : prev.length ? prev : parts,
                );
              }
            });
            setSaid((prev) => {
              const parts = spokenLead(reply, false);
              return parts.length >= prev.length && prev.every((p, i) => parts[i] === p) ? parts : prev.length ? prev : parts;
            });
            saved?.();
          } else {
            await go(next.action.text);
          }
        } catch {
          speakNow([CANNED_CHAT]);
        } finally {
          setSending(false);
        }
        return;
      }
      if (next.action.type === "work") {
        localSay.current = voice;
        speakNow([nextAck()]);
        workBusy.current = true;
        setSending(true);
        try {
          await go(next.action.text);
        } finally {
          setSending(false);
          workBusy.current = false;
          const done = workDone(stage.current);
          stage.current = done.stage;
          if (done.next) void askRef.current(done.next);
          else if (voice) {
            const chat = latest.current.chatId;
            const fromChat = chat ? await api.listMessages(chat).catch(() => latest.current.messages) : latest.current.messages;
            const last = [...fromChat].reverse().find((m) => m.role === "assistant" && m.content.trim());
            if (last) {
              void api.talkVoiceReply(chat ?? null, last.content, "summary", () => {}).then((sum) => {
                if (sum.trim()) setSaid(sentences(sum));
              }).catch(() => {});
            }
          }
        }
        return;
      }
    }

    void api.talkTimingRoute?.("chat model")?.catch(() => {});
    setSending(true);
    try {
      await go(text);
    } finally {
      setSending(false);
    }
  }, [asks, speakNow]);
  askRef.current = ask;

  // Pip starts talking as soon as a sentence is complete, while the rest is written.
  useEffect(() => {
    const a = asked.current;
    if (!on || !a || localSay.current) return;
    const from = lastAsked(messages);
    if (from < 0 || messages[from].id === a.before) return;
    const parts = messages.slice(from + 1).filter((m) => m.role === "assistant").map((m) => spokenLead(m.content));
    if (streamingText) parts.push(spokenLead(streamingText, true));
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

  useEffect(() => {
    if (!on || !talkTimingShown()) return;
    if (at === null && !sending) return;
    const pull = () => {
      const id = latest.current.chatId;
      void api
        .talkTiming?.(id)
        ?.then((got) => got && setTiming(got))
        ?.catch(() => {});
    };
    pull();
    // Prompt size and speed arrive when the model finishes, often after the first sound.
    const timer = window.setInterval(pull, 500);
    return () => {
      window.clearInterval(timer);
      pull();
    };
  }, [on, at, sending]);

  // The one after it is made meanwhile, so there is no gap between them.
  const following = at === null ? undefined : said[at + 1];
  useEffect(() => {
    if (on && following) speaker.prepare(following).catch(() => {});
  }, [on, following]);

  const working = sending || busy || workBusy.current;
  const speaking = at !== null;
  const pending = next < said.length;
  const barge = talkBargeEnabled() && echo;
  const state: Turn = { on, muted, asks, working, speaking, pending, barge, workListen: twoStage };
  const mine = micOpen(state);
  useEffect(() => {
    if (!on) return;
    void api.dictatePipTalking(barge && (speaking || pending) && !asks && !muted).catch(() => {});
  }, [on, barge, speaking, pending, asks, muted]);
  const cutIn = useCallback((stopWork = true) => {
    turn.current++;
    asked.current = null;
    speaker.stop();
    const haltWork = working && stopWork;
    if (haltWork) latest.current.stop();
    stage.current = interrupt(stage.current, haltWork);
    if (haltWork) workBusy.current = false;
    spoken.current = spokenReply(said, at);
    cut.current = true;
    stoppedOnCut.current = haltWork;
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
      // A spoken cut-in stops the voice. Running work keeps going unless they say stop.
      if (bargeCutsIn(turnNow.current)) haltTalk.current(!turnNow.current.workListen);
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
    hearing: ((barge && (speaking || pending)) || (twoStage && working && !speaking)) && !asks && !muted,
    ducked: ducked && barge && (speaking || pending) && !asks && !muted,
    timing: talkTimingShown() ? timing : null,
    /** macOS is asking about the microphone. */
    permission: mic.now?.phase === "permission",
    mute() {
      if (!muted) dictation.cancel();
      setMuted(!muted);
      setProblem(null);
    },
    /** Pip stops, and it is the person's turn. */
    cutIn: () => cutIn(true),
  };
}
