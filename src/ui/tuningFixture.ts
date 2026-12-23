import type { BacklogItem, ModelTuning, SuggestedChange, TuningDial } from "../api";

const choices: Record<TuningDial["id"], [string, string][]> = {
  toolMode: [
    ["native", "Built-in tool calling"],
    ["prompt", "Described in the prompt"],
  ],
  promptStyle: [
    ["full", "Full"],
    ["short", "Short, with fewer rules"],
  ],
  context: [
    ["full", "Use the whole context window"],
    ["4608", "Summarize older messages after about 4,600 tokens"],
  ],
  toolSet: [
    ["all", "All of them"],
    ["fewer", "The essentials"],
  ],
  temperature: [
    ["default", "The model's own default"],
    ["0", "0"],
    ["0.2", "0.2"],
    ["0.7", "0.7"],
    ["1", "1"],
  ],
  selfCheck: [
    ["off", "Off"],
    ["on", "Checks its answer once before finishing"],
  ],
  handoff: [
    ["ask", "Suggest one when it could help"],
    ["off", "Never suggest one"],
  ],
};

const dial = (id: TuningDial["id"], title: string, value: string, reason: string, samples: number, custom = false): TuningDial => {
  const label = choices[id].find(([v]) => v === value)?.[1] ?? value;
  return {
    id,
    title,
    value,
    label,
    reason,
    evidence: custom || samples === 0 ? "" : samples === 1 ? "Measured once" : samples === 2 ? "Measured twice" : `Measured ${samples} times`,
    confidence: samples === 0 ? "none" : samples === 1 ? "low" : "solid",
    samples,
    custom,
    autoLabel: custom ? "0.2" : label,
    choices: choices[id].map(([v, l]) => ({ value: v, label: l })),
  };
};

/** Example tuning for previews and tests; the wording matches `tuning.rs`. */
export const TUNED: ModelTuning = {
  model: "ollama::qwen2.5:7b",
  measured: true,
  enabled: true,
  tuned: true,
  computedAt: "2026-12-22T10:00:00Z",
  dials: [
    dial("toolMode", "Tools", "prompt", "It missed built-in tool calls in its probes, and did better with tools described in the prompt.", 8),
    dial("promptStyle", "Instructions", "short", "It missed instructions in its probes, so it gets fewer and more direct rules.", 3),
    dial("context", "Long chats", "full", "One recall map isn't enough to change this.", 1),
    dial("toolSet", "Tools on offer", "all", "It called tools well enough in its probes to choose from them all.", 4),
    dial("temperature", "Temperature", "0.7", "You chose this.", 4, true),
    dial("selfCheck", "Self-check", "on", "It missed some of what was asked in its probes, so it looks over its answer once. Answers take a little longer.", 3),
    dial("handoff", "Bigger models", "ask", "If a turn gets stuck, or needs something this model measured as weak at, the chat may offer a bigger model you have. Nothing switches without a yes.", 0),
  ],
};

export const UNMEASURED: ModelTuning = {
  ...TUNED,
  measured: false,
  tuned: false,
  dials: [
    dial("toolMode", "Tools", "native", "Tool calls haven't been measured, so this is the usual choice.", 0),
    dial("promptStyle", "Instructions", "full", "Following instructions hasn't been measured, so it gets the usual instructions.", 0),
    dial("context", "Long chats", "full", "How much it remembers hasn't been measured. A recall map in Lab measures it.", 0),
    dial("toolSet", "Tools on offer", "all", "Tool calls haven't been measured, so it sees every tool.", 0),
    dial("temperature", "Temperature", "default", "Nothing measured calls for a change.", 0),
    dial("selfCheck", "Self-check", "off", "Following instructions hasn't been measured, so answers aren't held up for a check.", 0),
    dial("handoff", "Bigger models", "ask", "If a turn gets stuck, or needs something this model measured as weak at, the chat may offer a bigger model you have. Nothing switches without a yes.", 0),
  ],
};

const suggestion = (id: string, change: SuggestedChange, why: string, source: "repairs" | "lab", evidence: number): BacklogItem => ({
  id,
  projectId: "",
  dedupe: `tuning:${TUNED.model}:${change.dial}:${change.value}`,
  title: `${change.title}: ${change.label}`,
  lane: "tune",
  why,
  check: "",
  target: null,
  files: [],
  size: "S",
  source,
  model: TUNED.model,
  evidence,
  state: "proposed",
  rank: -40,
  moved: false,
  note: null,
  change,
  createdAt: "2026-12-23T09:00:00Z",
  updatedAt: "2026-12-23T09:00:00Z",
});

/** Example suggestions; the wording matches `ratchet_learning.rs`. */
export const SUGGESTIONS: BacklogItem[] = [
  suggestion(
    "s1",
    { dial: "toolSet", value: "fewer", title: "Tools on offer", label: "The essentials", kinds: ["unknown_tool"] },
    "It called tools that don't exist 5 times in 3 runs over the last 14 days. Retries only put some of them right.",
    "repairs",
    5,
  ),
  suggestion(
    "s2",
    { dial: "temperature", value: "0.2", title: "Temperature", label: "0.2", kinds: [] },
    "In Lab, it passed 11 of 12 tests with temperature 0.2, and 2 of 12 with temperature 0.7.",
    "lab",
    24,
  ),
];
