import { useCallback, useEffect, useRef, useState } from "react";
import { api, type ContextUsage, type Decision, type Message, type TurnEdit } from "./api";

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
  const [notices, setNotices] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [stats, setStats] = useState<RunStats | null>(null);
  /** Streamed chunks per second while a reply is arriving: close to tokens per second. */
  const [liveRate, setLiveRate] = useState<number | null>(null);
  const [stepModel, setStepModel] = useState<string | null>(null);
  const [stepRoute, setStepRoute] = useState<string | null>(null);
  /** True from a routed step event until that step's message is saved. */
  const [stepLive, setStepLive] = useState(false);
  const [turnEdits, setTurnEdits] = useState<TurnEdit[]>([]);
  const convRef = useRef(conversationId);
  convRef.current = conversationId;
  // A chat that was created and sent to in one go: its messages arrive by events,
  // so don't reload them from the database when the id catches up.
  const adopted = useRef<string | null>(null);

  useEffect(() => {
    if (conversationId && conversationId === adopted.current) return;
    setNotices([]);
    setError(null);
    setStats(null);
    setContext(null);
    setStreamingThink("");
    setStepModel(null);
    setStepRoute(null);
    setStepLive(false);
    if (conversationId) {
      api.listMessages(conversationId).then(setMessages);
      api.listTurnEdits(conversationId).then(setTurnEdits);
    } else {
      setMessages([]);
      setTurnEdits([]);
    }
  }, [conversationId]);

  const busy = streamingText !== null;

  const send = useCallback(async (model: string, content: string, useTools: boolean, newId?: string) => {
    const id = newId ?? convRef.current;
    if (!id) return;
    if (newId) {
      adopted.current = newId;
      convRef.current = newId;
      setMessages([]);
    }
    setNotices([]);
    setError(null);
    setStats(null);
    setStreamingText("");
    setStreamingThink("");
    setStepModel(null);
    setStepRoute(null);
    setStepLive(false);
    const started = performance.now();
    let chunks = 0;
    let firstChunk = 0;
    let lastPaint = 0;
    setLiveRate(null);
    let toolCalls = 0;
    let failed = 0;
    try {
      await api.sendMessage(id, model, content, useTools, (ev) => {
        switch (ev.event) {
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
            break;
          case "thinkDelta":
            setStreamingThink((t) => t + ev.data.text);
            break;
          case "context":
            setContext(ev.data);
            break;
          case "step":
            setStepModel(ev.data.model);
            setStepRoute(ev.data.route);
            setStepLive(true);
            setStreamingText("");
            setStreamingThink("");
            break;
          case "delta": {
            setStreamingText((t) => (t ?? "") + ev.data.text);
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
            setMessages((m) => [...m, ev.data.message]);
            setStreamingText("");
            setStreamingThink("");
            setStepLive(false);
            break;
          case "approvalNeeded":
            setAwaiting((s) => new Set(s).add(ev.data.callId));
            break;
          case "toolResult":
            toolCalls += 1;
            if (!ev.data.message.toolOk) failed += 1;
            setMessages((m) => [...m, ev.data.message]);
            break;
          case "notice":
            setNotices((n) => [...n, ev.data.text]);
            break;
          case "finished":
            setStats({
              tokensPerSecond: ev.data.tokensPerSecond,
              seconds: (performance.now() - started) / 1000,
              toolCalls,
              failedToolCalls: failed,
              cancelled: ev.data.cancelled,
            });
            setStreamingText(null);
            setAwaiting(new Set());
            api.listTurnEdits(id).then(setTurnEdits);
            break;
        }
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setStreamingText(null);
      setStreamingThink("");
      setLiveRate(null);
    }
  }, []);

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
    notices,
    error,
    stats,
    liveRate,
    stepModel,
    stepRoute,
    stepLive,
    turnEdits,
    send,
    stop,
    decide,
    revert,
    setError,
  };
}
