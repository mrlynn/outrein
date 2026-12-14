import { useCallback, useEffect, useRef, useState } from "react";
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
} from "./api";

export interface RunStats {
  tokensPerSecond: number | null;
  /** Wall-clock seconds from send to finish. */
  seconds: number;
  toolCalls: number;
  failedToolCalls: number;
  cancelled: boolean;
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
  /** Counts runs, so a late suggestion from an earlier run is dropped. */
  const runSeq = useRef(0);
  const convRef = useRef(conversationId);
  convRef.current = conversationId;
  // A chat that was created and sent to in one go: its messages arrive by events,
  // so don't reload them from the database when the id catches up.
  const adopted = useRef<string | null>(null);

  useEffect(() => {
    if (conversationId && conversationId === adopted.current) return;
    setNotices([]);
    setStepLimit(null);
    setError(null);
    setStats(null);
    setContext(null);
    setStreamingThink("");
    setStepModel(null);
    setStepRoute(null);
    setStepLive(false);
    setReview(null);
    setReviewLocked(false);
    setPlan(null);
    setPlanLocked(false);
    setGoal(null);
    setSuggestion(null);
    setSuggesting(false);
    if (conversationId) {
      api.listMessages(conversationId).then(setMessages);
      api
        .goalForConversation(conversationId)
        .then((g) => {
          if (convRef.current === conversationId) setGoal(g);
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
   */
  const drive = useCallback(async (
    id: string,
    start: (onEvent: (ev: GoalEvent) => void) => Promise<unknown>,
    isGoal: boolean,
  ) => {
    setNotices([]);
    setStepLimit(null);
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
    const seq = ++runSeq.current;
    const started = performance.now();
    runState.start(id);
    let cancelled = false;
    let failedRun = false;
    let chunks = 0;
    let firstChunk = 0;
    let lastPaint = 0;
    setLiveRate(null);
    let toolCalls = 0;
    let failed = 0;
    // Streamed text is painted at most once per frame: a fast model sends
    // more chunks than the screen can show, and each paint re-renders the
    // reply's Markdown.
    let pendingText = "";
    let pendingThink = "";
    let frame = 0;
    const flush = () => {
      frame = 0;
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
        // A goal keeps running after the person switches chats; its events
        // belong to its own chat, which reloads from the database on return.
        if (convRef.current !== id) return;
        switch (ev.event) {
          case "goal":
            setGoal(ev.data);
            break;
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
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
          case "approvalNeeded":
            setAwaiting((s) => new Set(s).add(ev.data.callId));
            {
              // A call can be asked about twice (the tool, then a folder), so
              // each ask replaces the last hint for that call.
              const { callId, suggestedPattern, rule, hook, subagent, folder } = ev.data;
              setApprovalHints((h) => ({ ...h, [callId]: { suggestedPattern, rule, hook, subagent, folder } }));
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
            if (!isGoal) setStepLimit(ev.data.steps);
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
          case "finished":
            cancelled = ev.data.cancelled;
            drop();
            setStats({
              tokensPerSecond: ev.data.tokensPerSecond,
              seconds: (performance.now() - started) / 1000,
              toolCalls,
              failedToolCalls: failed,
              cancelled: ev.data.cancelled,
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
      setError(String(e));
    } finally {
      runState.finish({
        conversationId: id,
        background: convRef.current !== id || document.visibilityState === "hidden" || !document.hasFocus(),
        cancelled,
        failed: failedRun,
      });
      drop();
      setStreamingText(null);
      setStreamingThink("");
      setLiveRate(null);
    }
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
  };

  const send = useCallback(
    async (
      model: string,
      content: string,
      useTools: boolean,
      newId?: string,
      images: string[] = [],
      attachments: Attachment[] = [],
    ) => {
      const id = newId ?? convRef.current;
      if (!id) return;
      adopt(newId);
      await drive(
        id,
        (on) => api.sendMessage(id, model, content, useTools, on as (e: ChatEvent) => void, images, attachments),
        false,
      );
    },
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
      await send(model, content, useTools, undefined, images, attachments);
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



  const dismissSuggestion = useCallback(() => setSuggestion(null), []);

  const stop = useCallback(() => {
    if (convRef.current) api.cancelGeneration(convRef.current);
  }, []);

  const decide = useCallback((callId: string, decision: Decision) => {
    api.respondToolCall(callId, decision);
    setAwaiting((s) => {
      const next = new Set(s);
      next.delete(callId);
      return next;
    });
  }, []);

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

  const revert = useCallback(async (messageId: string) => {
    const id = convRef.current;
    if (!id) return;
    try {
      const report = await api.revertTurn(id, messageId);
      setNotices((n) => [...n, report.summary]);
      setTurnEdits(await api.listTurnEdits(id));
    } catch (e) {
      setError(String(e));
    }
  }, []);

  return {
    messages,
    streamingText,
    streamingThink,
    context,
    busy,
    awaiting,
    approvalHints,
    notices,
    stepLimit,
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
    runGoal,
    stop,
    decide,
    decideReview,
    decidePlan,
    revert,
    setError,
  };
}
