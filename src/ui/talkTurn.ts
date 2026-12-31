/**
 * Whose turn it is in Talk with Pip, with no microphone and no voice in it.
 * The hook in talk.ts only carries these answers out.
 *
 * Two-stage Talk can keep listening while the agent works. Approvals still
 * close the microphone, and a voice never answers a card.
 */

export type TalkPhase = "opening" | "listening" | "thinking" | "speaking" | "asking" | "muted";

export interface Turn {
  on: boolean;
  muted: boolean;
  asks: boolean;
  /** An answer is being written, or the last words are still being written down. */
  working: boolean;
  speaking: boolean;
  /** More sentences are waiting to be said. */
  pending: boolean;
  /** The setting is on and this Mac can cancel the echo of Pip's voice. */
  barge: boolean;
  /** Two-stage Talk: keep listening while the agent works. */
  workListen?: boolean;
}

/** The microphone stays open. Asking always wins: a voice must never answer a card. */
export function micOpen(t: Turn): boolean {
  if (!t.on || t.muted || t.asks) return false;
  if ((t.speaking || t.pending) && t.barge) return true;
  // Two-stage Talk keeps listening while the agent works. Approvals still close it.
  if (t.workListen && t.working && !t.speaking && !t.pending) return true;
  if (t.working || t.speaking || t.pending) return false;
  return true;
}

/** A spoken cut-in only stops Pip. It never allows or denies anything. */
export function bargeCutsIn(t: Turn): boolean {
  return t.on && (t.speaking || t.pending) && t.barge && !t.asks && !t.muted;
}

export function clickCutsIn(phase: TalkPhase): boolean {
  return phase === "speaking" || phase === "thinking";
}

/** What the conversation screen shows. */
export function phaseOf(t: Turn & { recording: boolean; finishing: boolean }): TalkPhase {
  if (t.asks) return "asking";
  if (t.speaking) return "speaking";
  if (t.working || t.finishing) return "thinking";
  if (t.muted) return "muted";
  if (t.recording) return "listening";
  return "opening";
}
