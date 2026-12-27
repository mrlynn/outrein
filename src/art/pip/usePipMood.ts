import { useEffect, useState } from "react";
import type { PipState } from "./Pip";
import { PIP_MOOD_DEBOUNCE_MS } from "./pipMoods";

export type PipSleep = "awake" | "drowsy" | "asleep" | "waking";
export type PipGreeting = "idle" | "dreaming" | "waking" | "working";

/** App activity the mood selector reads. Call sites publish; they do not pick poses. */
export interface PipSignals {
  typing: boolean;
  busy: boolean;
  streaming: boolean;
  tool: boolean;
  error: boolean;
  done: boolean;
  download: boolean;
  sleep: PipSleep;
  greeting: PipGreeting;
}

export const PIP_SIGNALS_IDLE: PipSignals = {
  typing: false,
  busy: false,
  streaming: false,
  tool: false,
  error: false,
  done: false,
  download: false,
  sleep: "awake",
  greeting: "idle",
};

type Listener = () => void;

let signals: PipSignals = { ...PIP_SIGNALS_IDLE };
const listeners = new Set<Listener>();
/** The assistant whose chat is current. Null means Pip is answering. */
let assistantId: string | null = null;
const assistantListeners = new Set<Listener>();

/** Map live app signals to a Pip pose. Urgent work wins over typing and greeting. */
export function pipMoodFrom(next: PipSignals): PipState {
  if (next.error) return "error";
  if (next.done) return "done";
  if (next.busy && (next.streaming || next.tool)) return "working";
  if (next.busy) return "thinking";
  if (next.download) return "working";
  if (next.sleep === "asleep" || next.sleep === "drowsy") return "dreaming";
  if (next.sleep === "waking") return "waking";
  if (next.typing) return "listening";
  return next.greeting;
}

/**
 * Hold a pose until it has been stable for `wait` ms, so moods never flap
 * faster than the debounce window.
 */
export function debounceMood(current: PipState, incoming: PipState, elapsed: number, wait = PIP_MOOD_DEBOUNCE_MS): PipState {
  if (incoming === current) return current;
  return elapsed >= wait ? incoming : current;
}

export function pipSignals(): PipSignals {
  return signals;
}

export function publishPipSignals(next: PipSignals) {
  signals = next;
  listeners.forEach((fn) => fn());
}

export function resetPipSignals() {
  signals = { ...PIP_SIGNALS_IDLE };
  listeners.forEach((fn) => fn());
  assistantId = null;
  assistantListeners.forEach((fn) => fn());
}

export function pipAssistantId(): string | null {
  return assistantId;
}

/** Publish which assistant is running the current chat. Other birds stay idle. */
export function publishPipAssistant(id: string | null) {
  if (assistantId === id) return;
  assistantId = id;
  assistantListeners.forEach((fn) => fn());
}

export function subscribePipAssistant(fn: Listener) {
  assistantListeners.add(fn);
  return () => {
    assistantListeners.delete(fn);
  };
}

export function subscribePipSignals(fn: Listener) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

/** Live pose from published app signals, debounced so it never jitters. */
export function usePipMood(): PipState {
  const [raw, setRaw] = useState(() => pipMoodFrom(pipSignals()));
  const [shown, setShown] = useState(raw);

  useEffect(() => subscribePipSignals(() => setRaw(pipMoodFrom(pipSignals()))), []);

  useEffect(() => {
    if (raw === shown) return;
    const id = window.setTimeout(() => setShown(raw), PIP_MOOD_DEBOUNCE_MS);
    return () => window.clearTimeout(id);
  }, [raw, shown]);

  return shown;
}

/** Mood for one assistant bird. Only the running assistant follows the work. */
export function useAssistantMood(id?: string | null): PipState {
  const mood = usePipMood();
  const [active, setActive] = useState(pipAssistantId);
  useEffect(() => subscribePipAssistant(() => setActive(pipAssistantId())), []);
  if (!id || id !== active) return "idle";
  return mood;
}
