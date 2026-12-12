import type { TraceStep } from "./api";

/** Swimlanes in the run debugger. Timing steps are omitted; they repeat the model duration. */
export type Lane = "setup" | "model" | "tool" | "subagent" | "result" | "repair" | "verify";

export function laneOf(kind: string): Lane | null {
  switch (kind) {
    case "system":
    case "tools":
    case "template":
    case "request":
      return "setup";
    case "model":
      return "model";
    case "tool_call":
    case "tool":
    case "permission":
    case "hook":
    case "skill":
      return "tool";
    case "subagent":
      return "subagent";
    case "tool_result":
      return "result";
    case "repair":
      return "repair";
    case "verify":
      return "verify";
    default:
      return null;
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
    default: {
      const unexpected: never = lane;
      return unexpected;
    }
  }
}

export const LANE_ORDER: Lane[] = ["setup", "model", "tool", "subagent", "result", "repair", "verify"];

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

/** Recovered failures over all named failures. No failures reads as "No repairs". */
export function repairRateText(steps: TraceStep[]): string {
  const failures = steps.filter((step) => step.failure);
  if (failures.length === 0) return "No repairs";
  const recovered = failures.filter((step) => step.failure?.recovered === true).length;
  const pct = Math.round((recovered / failures.length) * 100);
  return `${pct}%`;
}
