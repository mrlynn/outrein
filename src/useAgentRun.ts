import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { runState } from "./runState";
import {
  api,
  type ApprovalHint,
  type ChangesetDecision,
  type ChangesetView,
  type ChatEvent,
  type ContextUsage,
  type Decision,
  type Goal,
  type GoalEvent,
  type Message,
  type NextStepSuggestion,
  type PlanDecision,
  type PlanView,
  type TurnEdit,
  type TurnVersions,
  type Attachment,
  type AutoPick,
  type Handoff,
  type Stuck,
} from "./api";

/**
 * What a run that is still going looks like, kept up to date while the person
 * is in another chat or on a project page, so the chat shows it again on return.
 */
interface LiveRun {
  /** The reply being written now, or null between a goal's turns. */
  text: string | null;
  think: string;
  awaiting: Set<string>;
  hints: Record<string, ApprovalHint>;
  plan: PlanView | null;
  notices: string[];
  stepModel: string | null;
  stepRoute: string | null;
  stepLive: boolean;
}

/** Keeps a run's record in step with one of its events. */
function track(rec: LiveRun, ev: GoalEvent, isGoal: boolean) {
  switch (ev.event) {
    case "step":
      rec.text = "";
      rec.think = "";
      rec.stepModel = ev.data.model;
      rec.stepRoute = ev.data.route;
      rec.stepLive = true;
      break;
    case "delta":
      rec.text = (rec.text ?? "") + ev.data.text;
      break;
    case "thinkDelta":
      rec.think += ev.data.text;
      break;
    case "assistant":
      rec.text = "";
      rec.think = "";
      rec.stepLive = false;
      break;
    case "approvalNeeded": {
      const { callId, suggestedPattern, rule, hook, subagent, folder, gitSafety, branch, app, connect } = ev.data;
      rec.awaiting.add(callId);
      rec.hints[callId] = { suggestedPattern, rule, hook, subagent, folder, gitSafety, branch, app, connect };
      break;
    }
    case "planReady":
      rec.plan = ev.data.plan;
      break;
    case "planResolved":
      rec.plan = null;
      break;
    case "notice":
      rec.notices.push(ev.data.text);
      break;
    case "finished":
      rec.text = isGoal ? "" : null;
      rec.think = "";
      rec.awaiting = new Set();
      rec.hints = {};
      rec.plan = null;
      break;
    default:
      break;
  }
}

/**
 * The messages to show for a chat: what the database holds, then any that
 * arrived by events while it was being read.
 */
export function mergeMessages(id: string, stored: Message[], shown: Message[]): Message[] {
  const have = new Set(stored.map((m) => m.id));
  return [...stored, ...shown.filter((m) => m.conversationId === id && !have.has(m.id))];
}

export interface RunStats {
  tokensPerSecond: number | null;
  /** Wall-clock seconds from send to finish. */
  seconds: number;
  toolCalls: number;
  failedToolCalls: number;
  cancelled: boolean;
  /** Dollars a cloud provider charged for its steps. */
  cost?: number;
}

/** State and actions for one chat's agent runs: messages, streaming text, approvals. */
export function useAgentRun(conversationId: string | null) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [streamingText, setStreamingText] = useState<string | null>(null);
  const [streamingThink, setStreamingThink] = useState("");
  const [context, setContext] = useState<ContextUsage | null>(null);
  const [awaiting, setAwaiting] = useState<Set<string>>(new Set());
  const [approvalHints, setApprovalHints] = useState<Record<string, ApprovalHint>>({});
  const [notices, setNotices] = useState<string[]>([]);
  /** Set when the last turn stopped at its tool-step limit, so the chat can offer Continue. */
  const [stepLimit, setStepLimit] = useState<number | null>(null);
  const [stuck, setStuck] = useState<Stuck | null>(null);
  /** Stuck turns by chat, so the way out is still there after a visit elsewhere. */
  const stuckIn = useRef(new Map<string, Stuck>());
  /** A bigger model the last turn could go on with. Kept by chat, like a stuck turn. */
  const [handoff, setHandoff] = useState<Handoff | null>(null);
  const handoffIn = useRef(new Map<string, Handoff>());
  /** The models Pip picked in this chat, oldest first. */
  const [autoPicks, setAutoPicks] = useState<AutoPick[]>([]);
  /** The pick for the message being answered, as it happens. */
  const [justPicked, setJustPicked] = useState<AutoPick | null>(null);
  /** The tool-step limit a run works within, for "step 12 of 50". */
  const [maxSteps, setMaxSteps] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [stats, setStats] = useState<RunStats | null>(null);
  /** Streamed chunks per second while a reply is arriving: close to tokens per second. */
  const [liveRate, setLiveRate] = useState<number | null>(null);
  const [stepModel, setStepModel] = useState<string | null>(null);
  const [stepRoute, setStepRoute] = useState<string | null>(null);
  /** True from a routed step event until that step's message is saved. */
  const [stepLive, setStepLive] = useState(false);
  const [turnEdits, setTurnEdits] = useState<TurnEdit[]>([]);
  /** Turns with more than one version, for the ‹ n / m › navigator. */
  const [versions, setVersions] = useState<TurnVersions[]>([]);
  const [review, setReview] = useState<ChangesetView | null>(null);
  const [reviewLocked, setReviewLocked] = useState(false);
  const [plan, setPlan] = useState<PlanView | null>(null);
  const [planLocked, setPlanLocked] = useState(false);
  /** The chat's latest goal, if it has one. Updated live while the goal runs. */
  const [goal, setGoal] = useState<Goal | null>(null);
  /** A next message offered for the composer when the last turn ended. */
  const [suggestion, setSuggestion] = useState<NextStepSuggestion | null>(null);
  /** True while the next-step hook is writing that suggestion. */
  const [suggesting, setSuggesting] = useState(false);
  /** A revert that would lose later changes, waiting for a yes or no. */
  const [revertAsk, setRevertAsk] = useState<{ conversationId: string; messageId: string; files: string[] } | null>(null);
  /** Counts runs, so a late suggestion from an earlier run is dropped. */
  const runSeq = useRef(0);
  const convRef = useRef(conversationId);
  convRef.current = conversationId;
  // A chat that was created and sent to in one go: its messages arrive by events,
  // so don't reload them from the database when the id catches up.
  // That holds only for the render that adopts it: coming back to the chat
  // later must read its history again.
  const adopted = useRef<string | null>(null);
  /** Runs still going, by chat, whichever chat is on screen. */
  const live = useRef(new Map<string, LiveRun>());
  /** Counts chat switches, so text buffered for one visit isn't painted in the next. */
  const shown = useRef(0);

  useEffect(() => {
    const justAdopted = conversationId !== null && conversationId === adopted.current;
    adopted.current = null;
    if (justAdopted) return;
    shown.current += 1;
    const rec = conversationId ? live.current.get(conversationId) : undefined;
    setStepLimit(null);
    setStuck((conversationId && stuckIn.current.get(conversationId)) || null);
    setHandoff((conversationId && handoffIn.current.get(conversationId)) || null);
    setError(null);
    setStats(null);
    setContext(null);
    setReview(null);
    setReviewLocked(false);
    setPlanLocked(false);
    setGoal(null);
    setRevertAsk(null);
    setSuggestion(null);
    setSuggesting(false);
    setAutoPicks([]);
    setJustPicked(null);
    // A run that is still going in this chat picks up where it is now; any
    // other chat shows no reply in progress.
    setStreamingText(rec ? rec.text : null);
    setStreamingThink(rec?.think ?? "");
    setAwaiting(new Set(rec?.awaiting ?? []));
    setApprovalHints({ ...rec?.hints });
    setPlan(rec?.plan ?? null);
    setNotices(rec ? [...rec.notices] : []);
    setStepModel(rec?.stepModel ?? null);
    setStepRoute(rec?.stepRoute ?? null);
    setStepLive(rec?.stepLive ?? false);
    setLiveRate(null);
    if (conversationId) {
      const id = conversationId;
      api.listMessages(id).then((stored) => {
        if (convRef.current === id) setMessages((shown) => mergeMessages(id, stored, shown));
      });
      api
        .goalForConversation(conversationId)
        .then((g) => {
          if (convRef.current === conversationId) setGoal(g);
        })
        .catch(() => {});
      api
        .autoChoices(id)
        .then((stored) => {
          if (convRef.current !== id) return;
          // One that arrived meanwhile is kept, once.
          setAutoPicks((now) => [...stored, ...now.filter((p) => !stored.some((s) => s.messageId === p.messageId))]);
        })
        .catch(() => {});
      api.listTurnEdits(conversationId).then(setTurnEdits);
      api.pendingChangeset(conversationId).then((view) => {
        if (convRef.current === conversationId) setReview(view);
      });
    } else {
      setMessages([]);
      setTurnEdits([]);
      setVersions([]);
    }
  }, [conversationId]);

  const busy = streamingText !== null || goal?.status === "running";

  // The navigator follows the messages on screen once a run has finished.
  useEffect(() => {
    const id = conversationId;
    if (!id || busy) return;
    let live = true;
    api
      .turnVersions(id)
      .then((v) => live && convRef.current === id && setVersions(v))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [conversationId, busy, messages.length]);

  /**
   * Streams one run's events into state. A goal runs many turns in one go, so
   * a turn's `finished` keeps the chat busy until the goal itself returns.
   * Resolves to whether the message was saved before the run ended.
   */
  const drive = useCallback(async (
    id: string,
    start: (onEvent: (ev: GoalEvent) => void) => Promise<unknown>,
    isGoal: boolean,
  ) => {
    stuckIn.current.delete(id);
    handoffIn.current.delete(id);
    // A phone can start a run in a chat that isn't on screen.
    const here = convRef.current === id;
    if (here) {
      setNotices([]);
      setStepLimit(null);
      setStuck(null);
      setHandoff(null);
      setError(null);
      setStats(null);
      setStreamingText("");
      api
        .getStepLimit()
        .then((s) => setMaxSteps(s.maxSteps))
        .catch(() => {});
      setStreamingThink("");
      setStepModel(null);
      setStepRoute(null);
      setStepLive(false);
      setReview(null);
      setReviewLocked(false);
      setPlan(null);
      setPlanLocked(false);
      setSuggestion(null);
      setSuggesting(false);
      setLiveRate(null);
    }
    const seq = here ? ++runSeq.current : -1;
    const started = performance.now();
    const rec: LiveRun = {
      text: "",
      think: "",
      awaiting: new Set(),
      hints: {},
      plan: null,
      notices: [],
      stepModel: null,
      stepRoute: null,
      stepLive: false,
    };
    live.current.set(id, rec);
    runState.start(id);
    let cancelled = false;
    let failedRun = false;
    let saved = false;
    let chunks = 0;
    let firstChunk = 0;
    let lastPaint = 0;
    let toolCalls = 0;
    let failed = 0;
    let cost = 0;
    // Streamed text is painted at most once per frame: a fast model sends
    // more chunks than the screen can show, and each paint re-renders the
    // reply's Markdown.
    let pendingText = "";
    let pendingThink = "";
    let frame = 0;
    // Text buffered before the person switched chats is already in the
    // record, which the chat shows on return; painting it too would repeat it.
    let bufferedFor = shown.current;
    const flush = () => {
      frame = 0;
      if (bufferedFor !== shown.current) {
        pendingText = "";
        pendingThink = "";
        return;
      }
      if (pendingText) {
        const text = pendingText;
        pendingText = "";
        setStreamingText((t) => (t ?? "") + text);
      }
      if (pendingThink) {
        const text = pendingThink;
        pendingThink = "";
        setStreamingThink((t) => t + text);
      }
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(flush);
    };
    const drop = () => {
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
      pendingText = "";
      pendingThink = "";
    };
    try {
      await start((ev) => {
        track(rec, ev, isGoal);
        if (ev.event === "started") saved = true;
        // A run keeps going after the person leaves its chat. Its messages
        // are saved as they come, and the chat reads them again on return;
        // the record above keeps what isn't saved yet.
        if (ev.event === "stepLimit" && ev.data.stuck && !isGoal) {
          const why = ev.data.stuck;
          stuckIn.current.set(id, why);
          // The note says it, so the plain notice would repeat it.
          rec.notices = rec.notices.filter((text) => text !== why.text);
        }
        if (ev.event === "handoff" && !isGoal) handoffIn.current.set(id, ev.data.handoff);
        if (convRef.current !== id) return;
        if (bufferedFor !== shown.current) {
          pendingText = "";
          pendingThink = "";
          bufferedFor = shown.current;
        }
        switch (ev.event) {
          case "goal":
            setGoal(ev.data);
            break;
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
            break;
          case "autoPicked":
            setAutoPicks((p) => [...p, ev.data.pick]);
            setJustPicked(ev.data.pick);
            break;
          case "thinkDelta":
            pendingThink += ev.data.text;
            schedule();
            break;
          case "context":
            setContext(ev.data);
            break;
          case "step":
            drop();
            setStepModel(ev.data.model);
            setStepRoute(ev.data.route);
            setStepLive(true);
            setStreamingText("");
            setStreamingThink("");
            break;
          case "delta": {
            pendingText += ev.data.text;
            schedule();
            const now = performance.now();
            if (!firstChunk) firstChunk = now;
            chunks += 1;
            if (now - lastPaint > 250 && now - firstChunk > 400) {
              lastPaint = now;
              setLiveRate((chunks - 1) / ((now - firstChunk) / 1000));
            }
            break;
          }
          case "assistant":
            drop();
            setMessages((m) => [...m, ev.data.message]);
            setStreamingText("");
            setStreamingThink("");
            setStepLive(false);
            break;
          case "revised": {
            const fixed = ev.data.message;
            setMessages((m) => m.map((x) => (x.id === fixed.id ? fixed : x)));
            break;
          }
          case "approvalNeeded":
            setAwaiting((s) => new Set(s).add(ev.data.callId));
            {
              // A call can be asked about twice (the tool, then a folder), so
              // each ask replaces the last hint for that call.
              const { callId, suggestedPattern, rule, hook, subagent, folder, gitSafety, branch, app, connect } = ev.data;
              setApprovalHints((h) => ({
                ...h,
                [callId]: { suggestedPattern, rule, hook, subagent, folder, gitSafety, branch, app, connect },
              }));
            }
            break;
          case "toolResult":
            toolCalls += 1;
            if (!ev.data.message.toolOk) failed += 1;
            setMessages((m) => [...m, ev.data.message]);
            break;
          case "notice":
            setNotices((n) => [...n, ev.data.text]);
            break;
          case "stepLimit":
            // A goal starts its next turn by itself, so only a plain chat offers Continue.
            if (isGoal) break;
            if (ev.data.stuck) {
              const why = ev.data.stuck;
              setStuck(why);
              setNotices((n) => n.filter((text) => text !== why.text));
            } else {
              setStepLimit(ev.data.steps);
            }
            break;
          case "cost":
            cost += ev.data.dollars;
            break;
          case "handoff":
            // A goal carries on by itself, and says so in a notice.
            if (!isGoal) setHandoff(ev.data.handoff);
            break;
          case "changesetReady":
            setReview(ev.data.review);
            setReviewLocked(false);
            break;
          case "planReady":
            setPlan(ev.data.plan);
            setPlanLocked(false);
            break;
          case "planResolved":
            // Approved and rejected plans stay in the history as messages; the card goes away.
            setPlan(null);
            setPlanLocked(false);
            break;
          case "suggesting":
            if (seq === runSeq.current) setSuggesting(true);
            break;
          case "suggestion":
            if (seq === runSeq.current) {
              setSuggesting(false);
              setSuggestion(ev.data.suggestion);
            }
            break;
          case "changesetResolved":
            setReview(ev.data.review);
            setReviewLocked(false);
            api.listTurnEdits(id).then(setTurnEdits);
            break;
          case "verification":
            // The final outcome notice presents this evidence; tool cards retain its output.
            break;
          case "finished":
            cancelled = ev.data.cancelled;
            failedRun = ev.data.completion?.execution === "incomplete"
              || ev.data.completion?.execution === "failed"
              || ev.data.completion?.verification.status === "failed";
            drop();
            setStats({
              tokensPerSecond: ev.data.tokensPerSecond,
              seconds: (performance.now() - started) / 1000,
              toolCalls,
              failedToolCalls: failed,
              cancelled: ev.data.cancelled,
              cost,
            });
            setStreamingText(isGoal ? "" : null);
            setSuggesting(false);
            setAwaiting(new Set());
            setPlan(null);
            setApprovalHints({});
            api.listTurnEdits(id).then(setTurnEdits);
            break;
          default: {
            const unexpected: never = ev;
            void unexpected;
          }
        }
      });
    } catch (e) {
      failedRun = true;
      if (convRef.current === id) setError(String(e));
    } finally {
      if (live.current.get(id) === rec) live.current.delete(id);
      runState.finish({
        conversationId: id,
        background: convRef.current !== id || document.visibilityState === "hidden" || !document.hasFocus(),
        cancelled,
        failed: failedRun,
      });
      drop();
      // Another chat on screen has its own state, maybe its own run.
      if (convRef.current === id) {
        setStreamingText(null);
        setStreamingThink("");
        setLiveRate(null);
      }
    }
    return saved;
  }, []);

  // A goal started before the person left this chat and came back: it is
  // still running in the background, so follow it from the database.
  const following = goal?.status === "running" && streamingText === null;
  useEffect(() => {
    if (!following || !conversationId) return;
    const id = conversationId;
    const timer = window.setInterval(() => {
      api
        .goalForConversation(id)
        .then((g) => {
          if (convRef.current !== id) return;
          setGoal(g);
          api.listMessages(id).then(setMessages);
        })
        .catch(() => {});
    }, 3000);
    return () => window.clearInterval(timer);
  }, [following, conversationId]);

  /** Takes over a chat that was just created, so its first events aren't reloaded over. */
  const adopt = (newId?: string) => {
    if (!newId) return;
    adopted.current = newId;
    convRef.current = newId;
    setMessages([]);
    setAutoPicks([]);
  };

  const send = useCallback(
    async (
      model: string,
      content: string,
      useTools: boolean,
      newId?: string,
      images: string[] = [],
      attachments: Attachment[] = [],
      guest?: string,
      auto?: boolean,
      oneJob?: boolean,
      spoken?: boolean,
    ) => {
      const id = newId ?? convRef.current;
      if (!id) return false;
      adopt(newId);
      return drive(
        id,
        (on) => api.sendMessage(id, model, content, useTools, on as (e: ChatEvent) => void, images, attachments, guest, auto, oneJob, spoken),
        false,
      );
    },
    [drive],
  );

  /** Shows a run that was started elsewhere, such as on the person's phone. */
  const follow = useCallback(
    (id: string, start: (on: (ev: ChatEvent) => void) => Promise<void>) => drive(id, start as (on: (ev: GoalEvent) => void) => Promise<void>, false),
    [drive],
  );

  /**
   * Sends a turn again from one of the user's messages: the turn and
   * everything after it become a stored version. Retry sends the same text,
   * edit sends new text.
   */
  const resend = useCallback(
    async (
      messageId: string,
      model: string,
      content: string,
      useTools: boolean,
      images: string[] = [],
      attachments: Attachment[] = [],
      guest?: string,
      auto?: boolean,
    ) => {
      const id = convRef.current;
      if (!id) return;
      try {
        await api.branchTurn(id, messageId);
      } catch (e) {
        setError(String(e));
        return;
      }
      const rest = await api.listMessages(id);
      if (convRef.current !== id) return;
      setMessages(rest);
      setSuggestion(null);
      await send(model, content, useTools, undefined, images, attachments, guest, auto);
    },
    [send],
  );

  /** Shows another version of a turn. */
  const switchVersion = useCallback(async (branchId: string) => {
    const id = convRef.current;
    if (!id) return;
    try {
      const shown = await api.switchVersion(id, branchId);
      if (convRef.current !== id) return;
      setMessages(shown);
      setStats(null);
      setSuggestion(null);
      setVersions(await api.turnVersions(id));
    } catch (e) {
      setError(String(e));
    }
  }, []);

  /** Runs (or continues) a goal in this chat until it passes or stops. */
  const runGoal = useCallback(
    async (goalId: string, model: string, moreTurns?: number, newId?: string) => {
      const id = newId ?? convRef.current;
      if (!id) return;
      adopt(newId);
      await drive(id, (on) => api.runGoal(goalId, model, on, moreTurns), true);
      const latest = await api.goalForConversation(id).catch(() => null);
      if (convRef.current === id) {
        setGoal(latest);
        api.listMessages(id).then(setMessages);
      }
    },
    [drive],
  );



  /** Says no to the bigger model. The answer stays as it is. */
  const declineHandoff = useCallback(() => {
    const id = convRef.current;
    const declined = id && handoffIn.current.get(id);
    if (declined) {
      handoffIn.current.delete(id);
      api.declineHandoff(declined.id).catch(() => {});
    }
    setHandoff(null);
  }, []);

  /** Puts the stuck note away and keeps the answer. */
  const dismissStuck = useCallback(() => {
    if (convRef.current) stuckIn.current.delete(convRef.current);
    setStuck(null);
    declineHandoff();
  }, [declineHandoff]);

  const dismissSuggestion = useCallback(() => setSuggestion(null), []);

  const stop = useCallback(() => {
    if (convRef.current) api.cancelGeneration(convRef.current);
  }, []);

  /** Drops the buttons for an ask once it has an answer, from here or the menu bar. */
  const forget = useCallback((callId: string) => {
    for (const rec of live.current.values()) {
      rec.awaiting.delete(callId);
      delete rec.hints[callId];
    }
    setAwaiting((s) => {
      if (!s.has(callId)) return s;
      const next = new Set(s);
      next.delete(callId);
      return next;
    });
  }, []);

  const decide = useCallback(
    (callId: string, decision: Decision) => {
      api.respondToolCall(callId, decision);
      forget(callId);
    },
    [forget],
  );

  // The menu bar's menu can answer an ask too.
  useEffect(() => {
    const unlisten = listen<string>("approval-answered", (e) => forget(e.payload));
    // Outside the app (tests, browser preview) there is nothing to listen to.
    unlisten.catch(() => {});
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [forget]);

  const decideReview = useCallback(
    async (decision: ChangesetDecision) => {
      const id = review?.id;
      if (!id || reviewLocked) return;
      setReviewLocked(true);
      try {
        const resolved = await api.respondChangeset(id, decision);
        if (resolved) {
          setReview(resolved);
          setReviewLocked(false);
          const conv = convRef.current;
          if (conv) api.listTurnEdits(conv).then(setTurnEdits);
        }
      } catch (e) {
        setReviewLocked(false);
        setError(String(e));
      }
    },
    [review, reviewLocked],
  );

  const decidePlan = useCallback(
    async (decision: PlanDecision) => {
      const id = plan?.id;
      if (!id || planLocked) return;
      setPlanLocked(true);
      try {
        const delivered = await api.respondPlan(id, decision);
        if (!delivered) {
          setPlan(null);
          setPlanLocked(false);
          setNotices((n) => [...n, "That plan is no longer waiting. Send the message again to plan afresh."]);
        }
      } catch (e) {
        setPlanLocked(false);
        setError(String(e));
      }
    },
    [plan, planLocked],
  );

  /** Reverts a turn in chat `id`, asking first when files have changed since. */
  const revertIn = useCallback(async (id: string, messageId: string, overwrite: boolean) => {
    try {
      const report = await api.revertTurn(id, messageId, overwrite);
      const edits = await api.listTurnEdits(id);
      if (convRef.current !== id) return;
      if (report.changed.length) setRevertAsk({ conversationId: id, messageId, files: report.changed });
      else setNotices((n) => [...n, report.summary]);
      setTurnEdits(edits);
    } catch (e) {
      if (convRef.current === id) setError(String(e));
    }
  }, []);
  const revert = useCallback(
    async (messageId: string) => {
      if (convRef.current) await revertIn(convRef.current, messageId, false);
    },
    [revertIn],
  );
  const answerRevert = useCallback(
    async (overwrite: boolean) => {
      setRevertAsk(null);
      if (overwrite && revertAsk) await revertIn(revertAsk.conversationId, revertAsk.messageId, true);
    },
    [revertAsk, revertIn],
  );

  return {
    follow,
    messages,
    streamingText,
    streamingThink,
    context,
    busy,
    awaiting,
    approvalHints,
    notices,
    stepLimit,
    stuck,
    dismissStuck,
    handoff,
    declineHandoff,
    autoPicks,
    justPicked,
    maxSteps,
    error,
    stats,
    liveRate,
    stepModel,
    stepRoute,
    stepLive,
    turnEdits,
    versions,
    resend,
    switchVersion,
    review,
    reviewLocked,
    plan,
    planLocked,
    goal,
    setGoal,
    suggestion,
    suggesting,
    dismissSuggestion,
    send,
    setMessages,
    runGoal,
    stop,
    decide,
    decideReview,
    decidePlan,
    revert,
    revertAsk,
    answerRevert,
    setError,
  };
}
