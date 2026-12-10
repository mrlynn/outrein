import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Decision, type Message } from "./api";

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
  const [awaiting, setAwaiting] = useState<Set<string>>(new Set());
  const [notices, setNotices] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [stats, setStats] = useState<RunStats | null>(null);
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
    if (conversationId) api.listMessages(conversationId).then(setMessages);
    else setMessages([]);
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
    const started = performance.now();
    let toolCalls = 0;
    let failed = 0;
    try {
      await api.sendMessage(id, model, content, useTools, (ev) => {
        switch (ev.event) {
          case "started":
            setMessages((m) => [...m, ev.data.userMessage]);
            break;
          case "delta":
            setStreamingText((t) => (t ?? "") + ev.data.text);
            break;
          case "assistant":
            setMessages((m) => [...m, ev.data.message]);
            setStreamingText("");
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
            break;
        }
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setStreamingText(null);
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

  return { messages, streamingText, busy, awaiting, notices, error, stats, send, stop, decide, setError };
}
