import type { LabExperiment, LabTrial, StepRequest } from "../api";
import { defaultVariant } from "./logic";

const SYSTEM = "You are a careful assistant. Use tools when they help.";
const ASK = "What's the weather in Lisbon?";

const WEATHER_TOOL = [
  {
    type: "function",
    function: {
      name: "get_weather",
      description: "Look up the current weather for a city.",
      parameters: {
        type: "object",
        required: ["city"],
        properties: { city: { type: "string", description: "City name" } },
      },
    },
  },
];

function request(temperature: number): StepRequest {
  return {
    modelKey: "ollama::qwen2.5:7b",
    model: "qwen2.5:7b",
    messages: [
      { role: "system", content: SYSTEM },
      { role: "user", content: ASK },
    ],
    tools: WEATHER_TOOL,
    options: { numCtx: 4096, temperature, think: false, maxTokens: 512 },
    knownTools: ["get_weather"],
  };
}

function trial(variant: "a" | "b", repetition: number, passed: boolean, latencyMs: number): LabTrial {
  return {
    id: `${variant}-${repetition}`,
    variant,
    probeId: "tools.weather",
    title: "Weather tool",
    category: "tool_calling",
    repetition,
    passed,
    score: passed ? 1 : 0,
    repairRate: null,
    tokensPerSecond: 10,
    latencyMs,
    promptTokens: 80,
    steps: 1,
    traceId: `lab-${variant}-${repetition}`,
    request: repetition === 0 ? request(variant === "a" ? 0 : 0.8) : null,
  };
}

const variantA = defaultVariant();
const variantB = { ...variantA, temperature: 0.8 };

/** Preview experiment: temperature is the only dial, with the scorecard's worked example. */
export const LAB_EXPERIMENT: LabExperiment = {
  id: "lab-preview",
  title: "qwen2.5:7b · temperature",
  model: "ollama::qwen2.5:7b",
  modelDigest: "sha256:9f2c1b7a",
  dial: "temperature",
  differing: ["temperature"],
  confounded: false,
  repetitions: 3,
  variantA,
  variantB,
  probeIds: ["tools.weather"],
  createdAt: "2026-12-11T08:00:00Z",
  updatedAt: "2026-12-11T08:04:00Z",
  trials: [
    trial("a", 0, true, 100),
    trial("a", 1, true, 110),
    trial("a", 2, false, 90),
    trial("b", 0, true, 200),
    trial("b", 1, true, 210),
    trial("b", 2, true, 190),
  ],
};
