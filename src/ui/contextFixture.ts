import type { DeskMessage, ContextReport, ProjectUsage, Thread } from "../api";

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

const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();

/** Garden's threads: one working, one waiting for review, one queued, one done. */
export const THREADS: Thread[] = [
  { id: "pc6", projectId: "pp1", title: "Make a sowing calendar", state: "working", brief: "Using the seed catalogue and zone 7a frost dates, list what to sow indoors and outdoors each week from February to June.", report: null, branch: "openharness/make-a-sowing-calendar", workspace: null, changed: [], queuePos: null, updatedAt: ago(2) },
  { id: "th2", projectId: "pp1", title: "Draw up the bed plan", state: "review", brief: "Propose what goes in each bed.", report: "Wrote beds-2026.md: tomatoes and basil in bed 1, beans and squash in bed 2, roots in bed 3, with spacing in centimetres. Left the greenhouse plan for a later thread.", branch: "openharness/draw-up-the-bed-plan", workspace: null, changed: ["beds-2026.md", "README.md"], queuePos: null, updatedAt: ago(25) },
  { id: "th3", projectId: "pp1", title: "Price the drip irrigation", state: "queued", brief: "Find a drip irrigation kit for three 1.2 × 2.4 m beds and list the parts and prices.", report: null, branch: null, workspace: null, changed: [], queuePos: 1, updatedAt: ago(20) },
  { id: "pc7", projectId: "pp1", title: "Compost ratios for raised beds", state: "done", brief: "Work out compost ratios.", report: "Use 60 % topsoil, 30 % compost and 10 % grit; top up 5 cm of compost each spring.", branch: null, workspace: null, changed: [], queuePos: null, updatedAt: ago(60 * 26) },
];

export const DESK: DeskMessage[] = [
  { id: "dm1", projectId: "pp1", role: "person", text: "Where are we? And I want to know what drip irrigation will cost before I order seeds.", actions: [], threadId: null, createdAt: ago(22) },
  {
    id: "dm2",
    projectId: "pp1",
    role: "coordinator",
    text: "The sowing calendar is being written now, and the bed plan is ready for you to review: tomatoes and basil in bed 1, beans and squash in bed 2. I queued the irrigation pricing behind the calendar.",
    actions: [{ kind: "queue", title: "Price the drip irrigation", brief: "Find a drip irrigation kit for three 1.2 × 2.4 m beds and list the parts and prices.", threadId: "th3", status: "done", note: "Queued." }],
    threadId: null,
    createdAt: ago(21),
  },
  { id: "dm3", projectId: "pp1", role: "event", text: "“Draw up the bed plan” is ready for review (2 files changed). It says: Wrote beds-2026.md.", actions: [], threadId: "th2", createdAt: ago(20) },
  { id: "dm4", projectId: "pp1", role: "person", text: "We're skipping the greenhouse this year. Could someone also check which tomatoes resist blight?", actions: [], threadId: null, createdAt: ago(3) },
  {
    id: "dm5",
    projectId: "pp1",
    role: "coordinator",
    text: "Noted: no greenhouse this year. Here's a thread for blight-resistant tomatoes; start it when you're ready.",
    actions: [
      { kind: "remember", title: "", brief: "No greenhouse this year (decided 15 Dec).", threadId: null, status: "done", note: "Added to the brief." },
      { kind: "start", title: "Find blight-resistant tomatoes", brief: "List five tomato varieties that resist late blight and suit zone 7a, with days to harvest and where to buy seed.", threadId: null, status: "proposed", note: null },
    ],
    threadId: null,
    createdAt: ago(2),
  },
];
