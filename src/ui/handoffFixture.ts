import type { Handoff } from "../api";

/** Example suggestions for previews and tests; the wording matches `handoff.rs`. */
export const HANDOFF: Handoff = {
  id: "h1",
  cause: "weak",
  from: "ollama::qwen4:latest",
  to: "ollama::qwen4:14b",
  toName: "qwen4:14b",
  reason: "This needed code, and qwen4:latest got some of that wrong in its probes.",
  detail: "qwen4:14b is installed and fits in memory. It did well with code in its probes.",
};

export const STUCK_HANDOFF: Handoff = {
  ...HANDOFF,
  id: "h2",
  cause: "stuck",
  reason: "qwen4:latest got stuck on this.",
  detail: "qwen4:14b is installed and fits in memory. It did well with tool calls in its probes.",
};
