/**
 * Two-stage Talk with Pip, with no microphone in it. The voice stage answers
 * chat. Work runs in the background. A voice never answers a permission.
 */

import { CANNED_ACK, CANNED_QUEUE, CANNED_STOP, type TalkRoute } from "./talkRoute";

export type StageMode = "idle" | "voice" | "work";

export interface Stage {
  mode: StageMode;
  /** Requests waiting until the current work finishes. */
  queue: string[];
  lastWork: string | null;
}

export type StageAction =
  | { type: "chat"; text: string }
  | { type: "work"; text: string; ack: string }
  | { type: "queue"; text: string; say: string }
  | { type: "stop"; say: string }
  | { type: "ignore" };

export const emptyStage = (): Stage => ({ mode: "idle", queue: [], lastWork: null });

/** A spoken turn, after routing. Approvals ignore the voice. */
export function hear(stage: Stage, text: string, route: TalkRoute, asks: boolean): { stage: Stage; action: StageAction } {
  if (asks) return { stage, action: { type: "ignore" } };
  const said = text.trim();
  if (!said) return { stage, action: { type: "ignore" } };

  if (route === "stop") {
    if (stage.mode !== "work") return { stage: { ...stage, mode: "idle" }, action: { type: "chat", text: said } };
    return { stage: { ...emptyStage(), queue: [] }, action: { type: "stop", say: CANNED_STOP } };
  }

  if (stage.mode === "work") {
    if (route === "chat" || route === "unsure") return { stage, action: { type: "chat", text: said } };
    const next = route === "also" ? said.replace(/^(also|and also)\s+/i, "") : said;
    return { stage: { ...stage, queue: [...stage.queue, next] }, action: { type: "queue", text: next, say: CANNED_QUEUE } };
  }

  if (route === "work" || route === "also") {
    const task = route === "also" ? said.replace(/^(also|and also)\s+/i, "") : said;
    return { stage: { mode: "work", queue: stage.queue, lastWork: task }, action: { type: "work", text: task, ack: CANNED_ACK } };
  }

  return { stage: { ...stage, mode: "voice" }, action: { type: "chat", text: said } };
}

/** The work finished. The next queued task starts, if there is one. */
export function workDone(stage: Stage): { stage: Stage; next: string | null } {
  const [next, ...rest] = stage.queue;
  // Idle, with the rest still queued, so the next turn can start as work.
  if (next) return { stage: { mode: "idle", queue: rest, lastWork: next }, next };
  return { stage: { mode: "idle", queue: [], lastWork: stage.lastWork }, next: null };
}

/** Click, Space, or a spoken cut-in while Pip is answering. Work keeps going unless asked to stop. */
export function interrupt(stage: Stage, stopWork: boolean): Stage {
  if (stopWork) return emptyStage();
  if (stage.mode === "voice") return { ...stage, mode: "idle" };
  return stage;
}
