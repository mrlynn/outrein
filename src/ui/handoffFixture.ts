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

const CLOUD = {
  to: "openrouter::z-ai/glm-5.3-flash",
  toName: "GLM 5.3 Flash",
  provider: "OpenRouter",
  estimate: 0.012,
  messages: 6,
  memories: false,
  pastChats: false,
};

/** Nothing bigger on this Mac, so only the cloud is left. */
export const CLOUD_HANDOFF: Handoff = {
  ...HANDOFF,
  id: "h3",
  cause: "stuck",
  to: CLOUD.to,
  toName: CLOUD.toName,
  reason: "qwen4:latest got stuck on this.",
  detail: "No bigger model on this Mac fits the job. A cloud model might do better.",
  cloud: CLOUD,
};

/** A bigger model here, and the cloud beside it. */
export const EITHER_HANDOFF: Handoff = { ...HANDOFF, id: "h4", cloud: CLOUD };

export const STUCK_HANDOFF: Handoff = {
  ...HANDOFF,
  id: "h2",
  cause: "stuck",
  reason: "qwen4:latest got stuck on this.",
  detail: "qwen4:14b is installed and fits in memory. It did well with tool calls in its probes.",
};
