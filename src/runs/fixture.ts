import type { BakeoffDetail, CostEstimate, ProbeSession, RunSummary, StepRequest, TraceStep, TraceView } from "../api";

const COST: CostEstimate = {
  summary: "About half a minute · roughly a fifth of a watt-hour · estimate",
  energyWh: 0.17,
  electricityUsd: 0.00003,
  cloud: [],
  whPerPassed: null,
  watts: 18,
  powerSource: "estimated",
  durationBasis: "total",
  durationNs: 32_000_000_000,
  promptTokens: 420,
  completionTokens: 280,
  passed: 0,
  complete: true,
  usdPerKwh: 0.16,
  priceAsOf: "2025-12-02",
  assumptions: [
    "Estimated 18 W for this Mac, from the built-in chip table. Not a measurement of this run.",
    "Duration is the model server's total time. The harness around that request is not included.",
    "Electricity uses the rate in Settings. It is not a utility bill.",
  ],
};

const SYSTEM =
  "You are a careful assistant working in a local notes folder. Read files before you change them. Explain what you found in plain language.";

const READ_SCHEMA = [
  {
    type: "function",
    function: {
      name: "read_file",
      parameters: {
        type: "object",
        required: ["path"],
        properties: { path: { type: "string", description: "A path inside the workspace." } },
      },
    },
  },
];

const LONG_REPLY = `The notes file is a short kitchen log, not a recipe card. Here is what it actually says, and what is still missing.

## What the file contains

The first line is a title, **Sunday bread**. After that there are four notes:

- Flour was weighed in the morning, before the kitchen warmed up.
- The dough rested longer than the card asked for, because the room was cool.
- The loaf browned quickly once it went in, so the last few minutes were watched closely.
- A second loaf is planned, with a little less water.

## What is missing

The file never records the oven temperature, the bake time, or whether the crumb was open. Those are the facts a later bake would need. A useful next step is to add a short **Bake** section with those three lines, then read the file again to confirm the edit.

If you want, I can draft that section in the same plain voice as the rest of the log.`;

const REQUEST: StepRequest = {
  modelKey: "engine::gemma-4-12b-it-qat-q4_0",
  model: "gemma-4-12b-it-qat-q4_0",
  messages: [
    { role: "system", content: SYSTEM },
    { role: "user", content: "Read notes.md and tell me what is in it, and what a later bake would still need." },
  ],
  tools: READ_SCHEMA,
  options: { numCtx: 8192, temperature: 0.3, keepAlive: "15m" },
  knownTools: ["read_file"],
};

const FOLLOW_REQUEST: StepRequest = {
  ...REQUEST,
  messages: [
    ...REQUEST.messages,
    {
      role: "assistant",
      content: "",
      tool_calls: [{ function: { name: "read_file", arguments: { path: "notes.md" } } }],
    },
    {
      role: "tool",
      tool_name: "read_file",
      content: "# Sunday bread\n\nWeighed the flour in the morning.\nThe dough rested longer than the card asked.\nThe loaf browned quickly.\nA second loaf is planned, with a little less water.\n",
    },
  ],
};

export const READ_TRACE: TraceView = {
  id: "read-chat",
  conversationId: "read-chat",
  source: "chat",
  title: "Read the Sunday bread notes",
  model: "gemma-4-12b-it-qat-q4_0",
  createdAt: "2026-12-22T16:40:00Z",
  origin: "recorded",
  replayable: true,
  estimate: COST,
  steps: [
    { kind: "system", title: "System prompt", body: SYSTEM, atMs: 6, durationMs: null },
    { kind: "tools", title: "Tool schemas", body: JSON.stringify(READ_SCHEMA, null, 2), atMs: 10, durationMs: null },
    {
      kind: "template",
      title: "Messages sent · turn 1",
      body: "The harness sends these messages in order. The model server then applies this model's chat template.",
      atMs: 14,
      durationMs: null,
    },
    {
      kind: "model",
      title: "Model turn 1",
      body: "(no text — the model asked for tools)",
      atMs: 1840,
      durationMs: 1820,
      request: REQUEST,
      response: {
        content: "",
        doneReason: "stop",
        promptEvalCount: 210,
        evalCount: 24,
        promptEvalDuration: 40_000_000,
        evalDuration: 90_000_000,
        loadDuration: 20_000_000,
      },
      context: { system: 48, tools: 62, history: 28, reply: 24, numCtx: 8192, promptEvalCount: 210, truncated: false, compacted: false },
    },
    {
      kind: "tool_call",
      title: "Tool call · read_file",
      body: '{"path":"notes.md"}',
      atMs: 1860,
      durationMs: null,
      raw: '{"path":"notes.md"}',
    },
    {
      kind: "tool_result",
      title: "Tool result · read_file · ok",
      body: "# Sunday bread\n\nWeighed the flour in the morning.\nThe dough rested longer than the card asked.\nThe loaf browned quickly.\nA second loaf is planned, with a little less water.\n",
      atMs: 1920,
      durationMs: 40,
    },
    {
      kind: "hook",
      title: "Hook · turn stop · built-in next step · suggested a next step",
      body: JSON.stringify(
        {
          model: "gemma-4-12b-it-qat-q4_0",
          summary: "The notes are readable, and the bake facts are still missing.",
          suggestion: "Add a Bake section with oven temperature, time, and how the crumb looked.",
        },
        null,
        2,
      ),
      atMs: 2940,
      durationMs: 980,
    },
    {
      kind: "template",
      title: "Messages sent · turn 2",
      body: "The harness sends these messages in order. The model server then applies this model's chat template.",
      atMs: 2960,
      durationMs: null,
    },
    {
      kind: "model",
      title: "Model turn 2",
      body: LONG_REPLY,
      atMs: 8120,
      durationMs: 5100,
      request: FOLLOW_REQUEST,
      response: {
        content: LONG_REPLY,
        doneReason: "stop",
        promptEvalCount: 480,
        evalCount: 260,
        promptEvalDuration: 80_000_000,
        evalDuration: 420_000_000,
      },
      context: { system: 48, tools: 62, history: 180, reply: 260, numCtx: 8192, promptEvalCount: 480, truncated: false, compacted: false },
    },
  ],
};

const COMPARE_TRACE: TraceView = {
  ...READ_TRACE,
  id: "compare-read",
  conversationId: null,
  source: "compare",
  title: "Compare · Sunday bread notes",
  createdAt: "2026-12-22T15:10:00Z",
};

const FORK_TRACE: TraceView = {
  ...READ_TRACE,
  id: "fork-read",
  conversationId: null,
  source: "fork",
  title: "Fork · Read the Sunday bread notes",
  parentId: READ_TRACE.id,
  parentTitle: READ_TRACE.title,
  parentSteps: READ_TRACE.steps,
  forkStep: READ_TRACE.steps.findIndex((step) => step.kind === "model"),
  createdAt: "2026-12-22T16:55:00Z",
};

const LAB_TRACE: TraceView = {
  ...READ_TRACE,
  id: "lab-read",
  conversationId: null,
  source: "lab",
  title: "Lab · notes with a shorter system prompt",
  createdAt: "2026-12-21T19:20:00Z",
};

const EMPTY_TRACE: TraceView = {
  id: "empty-chat",
  conversationId: "empty-chat",
  source: "chat",
  title: "A chat that recorded no steps",
  model: "qwen2.5:7b",
  createdAt: "2026-12-21T11:00:00Z",
  origin: "recorded",
  replayable: false,
  steps: [],
};

const PROBE_STEPS: TraceStep[] = [
  { kind: "system", title: "System prompt", body: "Answer with the number only.", atMs: 4, durationMs: null },
  {
    kind: "model",
    title: "Model turn 1",
    body: "391",
    atMs: 640,
    durationMs: 620,
    request: {
      modelKey: "ollama::qwen2.5:7b",
      model: "qwen2.5:7b",
      messages: [
        { role: "system", content: "Answer with the number only." },
        { role: "user", content: "What is 17 × 23?" },
      ],
      options: { numCtx: 4096, temperature: 0 },
    },
    response: { content: "391", doneReason: "stop", promptEvalCount: 40, evalCount: 2 },
  },
];

export const READ_PROBE: ProbeSession = {
  id: "read-probe",
  title: "Product probe · 1 model",
  models: ["ollama::qwen2.5:7b"],
  createdAt: "2026-12-22T14:05:00Z",
  estimate: COST,
  results: [
    {
      id: "reason.product-qwen",
      probeId: "reason.product",
      title: "Product",
      category: "reasoning",
      model: "ollama::qwen2.5:7b",
      score: 1,
      passed: true,
      latencyMs: 640,
      tokensPerSecond: 32,
      output: "391",
      detail: "Matched the expected value.",
      error: null,
      traceId: "read-probe-trace",
      steps: PROBE_STEPS,
    },
  ],
};

export const READ_BAKEOFF: BakeoffDetail = {
  id: "read-bakeoff",
  prompt: "Read notes.md and list what a later bake would still need.",
  workspace: "/tmp/notes",
  profileId: null,
  createdAt: "2026-12-22T13:30:00Z",
  estimate: COST,
  runs: [
    {
      id: "bake-a",
      model: "qwen2.5:7b",
      ordinal: 0,
      verifyOk: true,
      steps: 4,
      toolCalls: 1,
      additions: 3,
      deletions: 0,
      tokensPerSecond: 34,
      wallMs: 8200,
      errors: 0,
      jsonRepairs: 0,
      diff: "",
      error: null,
    },
    {
      id: "bake-b",
      model: "gemma-4-12b-it-qat-q4_0",
      ordinal: 1,
      verifyOk: false,
      steps: 5,
      toolCalls: 1,
      additions: 1,
      deletions: 0,
      tokensPerSecond: 22,
      wallMs: 11400,
      errors: 0,
      jsonRepairs: 0,
      diff: "",
      error: null,
    },
  ],
};

export const READ_RUNS: RunSummary[] = [
  { id: READ_TRACE.id, kind: "chat", title: READ_TRACE.title, subtitle: READ_TRACE.model ?? "chat", createdAt: READ_TRACE.createdAt },
  { id: FORK_TRACE.id, kind: "fork", title: FORK_TRACE.title, subtitle: READ_TRACE.model ?? "fork", createdAt: FORK_TRACE.createdAt },
  { id: COMPARE_TRACE.id, kind: "compare", title: COMPARE_TRACE.title, subtitle: "2 models", createdAt: COMPARE_TRACE.createdAt },
  { id: READ_PROBE.id, kind: "probe", title: READ_PROBE.title, subtitle: "1 result", createdAt: READ_PROBE.createdAt },
  { id: READ_BAKEOFF.id, kind: "bakeoff", title: "Bake-off · Sunday bread notes", subtitle: "2 models", createdAt: READ_BAKEOFF.createdAt },
  { id: LAB_TRACE.id, kind: "lab", title: LAB_TRACE.title, subtitle: "Harness lab", createdAt: LAB_TRACE.createdAt },
  { id: EMPTY_TRACE.id, kind: "chat", title: EMPTY_TRACE.title, subtitle: EMPTY_TRACE.model ?? "chat", createdAt: EMPTY_TRACE.createdAt },
];

export const READ_TRACES: Record<string, TraceView> = {
  [READ_TRACE.id]: READ_TRACE,
  [FORK_TRACE.id]: FORK_TRACE,
  [COMPARE_TRACE.id]: COMPARE_TRACE,
  [LAB_TRACE.id]: LAB_TRACE,
  [EMPTY_TRACE.id]: EMPTY_TRACE,
};

export const READ_PROBES: Record<string, ProbeSession> = {
  [READ_PROBE.id]: READ_PROBE,
};

export const READ_BAKEOFFS: Record<string, BakeoffDetail> = {
  [READ_BAKEOFF.id]: READ_BAKEOFF,
};

export const READ_MODEL_AT = READ_TRACE.steps.findIndex((step) => step.title === "Model turn 2");
export const READ_TOOL_AT = READ_TRACE.steps.findIndex((step) => step.kind === "tool_call");
