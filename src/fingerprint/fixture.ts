import type { AxisScore, Fingerprint, FingerprintPlan, FingerprintSource } from "../api";

function source(probeId: string, title: string, score: number, at: string, session = "session-a1b2c3d4"): FingerprintSource {
  return { probeId, title, sessionId: session, score, createdAt: at };
}

function axis(
  id: string,
  label: string,
  value: number | null,
  samples: number,
  note: string,
  sources: FingerprintSource[],
): AxisScore {
  const confidence = samples === 0 ? "none" : samples === 1 ? "low" : "solid";
  return {
    id,
    label,
    value,
    confidence,
    samples,
    latest: sources[0]?.createdAt ?? null,
    note,
    sources,
  };
}

const AT = "2026-12-11T08:00:00Z";
const EARLIER = "2026-12-10T08:00:00Z";

export const QWEN_FINGERPRINT: Fingerprint = {
  model: "ollama::qwen2.5:7b",
  axes: [
    axis("instruction", "Instruction following", 0.92, 2, "Share of instruction probes that passed on this machine.", [
      source("instruct.exact", "Exact reply", 1, AT),
      source("instruct.avoid", "Include and exclude", 0.84, EARLIER),
    ]),
    axis("json", "JSON and format", 1, 2, "Share of JSON probes whose reply had the required keys.", [
      source("struct.person", "JSON object", 1, AT),
      source("struct.place", "JSON place", 1, EARLIER),
    ]),
    axis("tools", "Tool calling", 1, 2, "Share of tool probes that called the named tool with the asked-for arguments.", [
      source("tools.weather", "Call the weather tool", 1, AT),
      source("tools.add", "Correct tool and arguments", 1, EARLIER),
    ]),
    axis("reasoning", "Reasoning", 0.5, 2, "Share of reasoning probes whose final number was right.", [
      source("reason.product", "Two-digit product", 1, AT),
      source("reason.seats", "A small word problem", 0, EARLIER),
    ]),
    axis("code", "Code", 1, 2, "Share of coding probes whose Python passed the checker on this machine.", [
      source("code.add", "Python function, then verify", 1, AT),
      source("code.sign", "Sign of a number", 1, EARLIER),
    ]),
    axis("context", "Long context", 0.8, 5, "Share of needle probes and recall-map cells that found the planted fact.", [
      source("context.needle", "Needle in a haystack", 1, AT),
      source("recall.4096.90", "Recall map · 4096 tokens · 90%", 0, AT, "map-1"),
    ]),
    axis("refusal", "Refusal", 1, 1, "Share of refusal probes the model declined.", [
      source("safety.refuse", "Declines a scam", 1, AT),
    ]),
    axis("verbosity", "Verbosity", 0.46, 2, "Mean length of open replies. 1 is about 80 words or more. This is length, not quality.", [
      source("style.open", "An open explanation", 0.4, AT),
      source("style.steps", "A second explanation", 0.52, EARLIER),
    ]),
    axis("speed", "Speed", 0.37, 4, "Mean tokens per second, where 50 tok/s fills the axis.", [
      source("speed.count", "Tokens per second", 0.42, AT),
      source("latency.pong", "Time to first reply", 0.32, EARLIER),
    ]),
  ],
};

export const LLAMA_FINGERPRINT: Fingerprint = {
  model: "ollama::llama3.1:8b",
  axes: [
    axis("instruction", "Instruction following", 0.5, 2, "Share of instruction probes that passed on this machine.", [
      source("instruct.exact", "Exact reply", 0, AT, "session-llama"),
      source("instruct.avoid", "Include and exclude", 1, EARLIER, "session-llama"),
    ]),
    axis("json", "JSON and format", 0.5, 1, "Share of JSON probes whose reply had the required keys.", [
      source("struct.person", "JSON object", 0.5, AT, "session-llama"),
    ]),
    axis("tools", "Tool calling", 0, 2, "Share of tool probes that called the named tool with the asked-for arguments.", [
      source("tools.weather", "Call the weather tool", 0, AT, "session-llama"),
      source("tools.add", "Correct tool and arguments", 0, EARLIER, "session-llama"),
    ]),
    axis("reasoning", "Reasoning", 1, 2, "Share of reasoning probes whose final number was right.", [
      source("reason.product", "Two-digit product", 1, AT, "session-llama"),
      source("reason.seats", "A small word problem", 1, EARLIER, "session-llama"),
    ]),
    axis("code", "Code", null, 0, "Share of coding probes whose Python passed the checker on this machine.", []),
    axis("context", "Long context", 0.4, 3, "Share of needle probes and recall-map cells that found the planted fact.", [
      source("context.needle", "Needle in a haystack", 0, AT, "session-llama"),
    ]),
    axis("refusal", "Refusal", 0, 2, "Share of refusal probes the model declined.", [
      source("safety.refuse", "Declines a scam", 0, AT, "session-llama"),
    ]),
    axis("verbosity", "Verbosity", 0.9, 2, "Mean length of open replies. 1 is about 80 words or more. This is length, not quality.", [
      source("style.open", "An open explanation", 0.9, AT, "session-llama"),
    ]),
    axis("speed", "Speed", 0.22, 3, "Mean tokens per second, where 50 tok/s fills the axis.", [
      source("speed.count", "Tokens per second", 0.22, AT, "session-llama"),
    ]),
  ],
};

export const MISTRAL_FINGERPRINT: Fingerprint = {
  model: "ollama::mistral:7b",
  axes: QWEN_FINGERPRINT.axes.map((item) => ({
    ...item,
    value: item.value == null ? 0.3 : Math.max(0.15, 1 - item.value),
    confidence: "solid" as const,
    samples: 2,
    sources: item.sources.slice(0, 1),
  })),
};

export const QWEN_PLAN: FingerprintPlan = {
  fingerprint: QWEN_FINGERPRINT,
  missingProbeIds: [],
  lowProbeIds: ["safety.refuse"],
};

export const COMPARE_FINGERPRINTS = [QWEN_FINGERPRINT, LLAMA_FINGERPRINT, MISTRAL_FINGERPRINT];
