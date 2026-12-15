import type { ContextReport, ProjectUsage } from "../api";

const usage: ProjectUsage = {
  week: { steps: 184, promptTokens: 2_412_000, outputTokens: 96_400, modelMs: 41 * 60_000, wallMs: 58 * 60_000 },
  all: { steps: 611, promptTokens: 7_930_000, outputTokens: 301_000, modelMs: 2.6 * 3_600_000, wallMs: 3.4 * 3_600_000 },
};

/** A 32k window: the files are cut to their share, plenty left for the chat. */
export const CONTEXT_ROOMY: { report: ContextReport; usage: ProjectUsage } = {
  report: {
    model: "ollama::qwen4:latest",
    window: 32_768,
    windowAuto: true,
    layers: [
      { key: "tools", label: "Tools", tokens: 4_710, full: 4_710, budget: null, trimmed: false, measured: true },
      { key: "harness", label: "Harness and folder map", tokens: 1_840, full: 1_840, budget: null, trimmed: false, measured: true },
      { key: "sleep", label: "Sleep note", tokens: 120, full: 120, budget: null, trimmed: false, measured: true },
      { key: "memory", label: "Your memory", tokens: 610, full: 610, budget: 1_638, trimmed: false, measured: true },
      { key: "instructions", label: "Goal and instructions", tokens: 240, full: 240, budget: 1_638, trimmed: false, measured: true },
      { key: "brief", label: "Project brief", tokens: 190, full: 190, budget: 1_500, trimmed: false, measured: true },
      { key: "files", label: "Project files", tokens: 3_190, full: 11_400, budget: 3_276, trimmed: true, measured: true },
      { key: "wiki", label: "Wiki index", tokens: 880, full: 880, budget: 1_638, trimmed: false, measured: true },
    ],
    reply: 2_048,
    chatRoom: 18_940,
    tight: false,
  },
  usage,
};

/** An 8k window: almost nothing is left for the conversation. */
export const CONTEXT_TIGHT: { report: ContextReport; usage: ProjectUsage } = {
  report: {
    model: "ollama::qwen3:8b",
    window: 8_192,
    windowAuto: false,
    layers: [
      { key: "tools", label: "Tools", tokens: 4_700, full: 4_700, budget: null, trimmed: false, measured: false },
      { key: "harness", label: "Harness and folder map", tokens: 620, full: 620, budget: null, trimmed: false, measured: true },
      { key: "sleep", label: "Sleep note", tokens: 120, full: 120, budget: null, trimmed: false, measured: true },
      { key: "memory", label: "Your memory", tokens: 400, full: 610, budget: 409, trimmed: true, measured: true },
      { key: "instructions", label: "Goal and instructions", tokens: 240, full: 240, budget: 409, trimmed: false, measured: true },
      { key: "brief", label: "Project brief", tokens: 190, full: 190, budget: 409, trimmed: false, measured: true },
      { key: "files", label: "Project files", tokens: 60, full: 11_400, budget: 819, trimmed: true, measured: true },
      { key: "wiki", label: "Wiki index", tokens: 400, full: 880, budget: 409, trimmed: true, measured: true },
    ],
    reply: 2_048,
    chatRoom: 0,
    tight: true,
  },
  usage,
};

/** The Garden project's brief, as a kickoff would leave it. */
export const BRIEF = `# Garden brief

## Status

Three raised beds and a greenhouse, nothing sown yet. The bed plan exists; the sowing calendar doesn't.

## Key facts

- The project's folder is \`/Users/michael/Documents/Garden\`.
- Zone 7a: last frost around April 15.
- Beds are 1.2 m × 2.4 m.

## Decisions

_None yet._

## Recent

- Brief started from the goal and a look at the folder.
`;
