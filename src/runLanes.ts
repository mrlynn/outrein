import type { TraceStep } from "./api";

/** What a step was, for its label and colour in the run debugger. */
export type Lane = "setup" | "model" | "tool" | "subagent" | "result" | "repair" | "verify" | "outcome";

/** Timing steps are left out because they repeat the model's duration. A kind this list doesn't know still shows. */
export function laneOf(kind: string): Lane | null {
  switch (kind) {
    case "system":
    case "tools":
    case "template":
    case "request":
    case "plan":
      return "setup";
    case "model":
      return "model";
    case "tool_call":
    case "tool":
    case "permission":
    case "hook":
    case "skill":
    case "git":
    case "computer":
      return "tool";
    case "subagent":
      return "subagent";
    case "tool_result":
      return "result";
    case "repair":
    case "guard":
    case "handoff":
      return "repair";
    case "verify":
    case "check":
    case "image_review":
      return "verify";
    case "completion":
      return "outcome";
    case "timing":
      return null;
    default:
      return "setup";
  }
}

export function laneLabel(lane: Lane): string {
  switch (lane) {
    case "setup":
      return "Setup";
    case "model":
      return "Model";
    case "tool":
      return "Tool call";
    case "subagent":
      return "Subagent";
    case "result":
      return "Result";
    case "repair":
      return "Repair";
    case "verify":
      return "Verify";
    case "outcome":
      return "Outcome";
    default: {
      const unexpected: never = lane;
      return unexpected;
    }
  }
}

export function laneVar(lane: Lane): string {
  return `var(--oh-lane-${lane})`;
}

export interface VisibleStep {
  step: TraceStep;
  index: number;
  lane: Lane;
}

export function visibleSteps(steps: TraceStep[]): VisibleStep[] {
  const out: VisibleStep[] = [];
  steps.forEach((step, index) => {
    const lane = laneOf(step.kind);
    if (lane) out.push({ step, index, lane });
  });
  return out;
}

/** `atMs` is when the step finished, so a bar starts one duration earlier. */
export function stepWindow(step: TraceStep): { start: number; end: number } {
  const end = step.atMs;
  const start = step.durationMs != null ? Math.max(0, end - step.durationMs) : end;
  return { start, end: Math.max(end, start) };
}

export function formatMs(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const seconds = ms / 1000;
  return `${seconds < 10 ? seconds.toFixed(2) : seconds.toFixed(1)} s`;
}

/** A short duration for labels in tight places, such as "9 s". */
export function formatMsShort(ms: number): string {
  if (ms < 1000) return "<1 s";
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return seconds % 60 && minutes < 10 ? `${minutes} min ${seconds % 60} s` : `${Math.round(seconds / 60)} min`;
  const total = Math.round(seconds / 60);
  const hours = Math.floor(total / 60);
  return total % 60 ? `${hours} h ${total % 60} min` : `${hours} h`;
}

/** A duration a person can read without counting digits. */
export function formatMsPlain(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "";
  if (ms < 1000) return "under a second";
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return seconds === 1 ? "about 1 second" : `about ${seconds} seconds`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return minutes === 1 ? "about 1 minute" : `about ${minutes} minutes`;
  const hours = Math.round(minutes / 60);
  return hours === 1 ? "about 1 hour" : `about ${hours} hours`;
}

/** Recovered failures over all named failures. No failures reads as "No repairs". */
export function repairRateText(steps: TraceStep[]): string {
  const failures = steps.filter((step) => step.failure);
  if (failures.length === 0) return "No repairs";
  const recovered = failures.filter((step) => step.failure?.recovered === true).length;
  const pct = Math.round((recovered / failures.length) * 100);
  return `${pct}%`;
}
