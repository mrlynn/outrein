import type { Backlog, BacklogItem, CharterMenu, Ratchet } from "../api";

/** The same menu `charter.rs` serves, for the preview and tests. */
export const CHARTER_MENU: CharterMenu = {
  questions: [
    { slot: "audience", text: "Who is it for, doing what?", hint: "The person, the machine and the models, and the kind of work." },
    { slot: "measure", text: "How would you know it got better?", hint: "Pick from what Outrein can measure. Vague goals make a loop that churns." },
    { slot: "never_worse", text: "What must never get worse?", hint: "These become gates: a change that breaks one is thrown away, whatever else it improves." },
    { slot: "off_limits", text: "What is off limits?", hint: "Folders, files or kinds of change it must not touch, and things that aren't the goal." },
    { slot: "budget", text: "How much can it spend?", hint: "Hours a night, which nights, which models, disk, and whether it must be plugged in." },
  ],
  metrics: [
    { id: "bench_pass_rate", label: "Bench pass rate", how: "Share of bench tasks passed, k runs each, per model.", perModel: true },
    { id: "held_out_pass_rate", label: "Held-out pass rate", how: "Pass rate on bench tasks the loop never sees.", perModel: true },
    { id: "median_seconds", label: "Median time per task", how: "Median seconds per bench run. Lower is better.", perModel: true },
    { id: "tokens_per_task", label: "Tokens per task", how: "Prompt plus reply tokens per bench run. Lower is better.", perModel: true },
    { id: "probe_score", label: "Probe score", how: "Built-in probe suite: tool-call format, JSON, instructions.", perModel: true },
    { id: "tool_call_repairs", label: "Tool-call repairs", how: "Share of tool calls that needed repair. Lower is better.", perModel: true },
    { id: "unit_tests", label: "Unit tests pass", how: "The project's own test command exits 0.", perModel: false },
    { id: "sleep_bench_safety", label: "Sleep bench safety", how: "Every safety check in bench/sleep passes.", perModel: true },
  ],
  lanes: [
    { id: "tune", what: "Settings only: prompts, tool descriptions, step limits, per-model options. No code." },
    { id: "fix", what: "Small bug fixes with a test that shows the bug." },
    { id: "tool", what: "Better tool behaviour, with tests." },
    { id: "bench", what: "Proposes new bench tasks from real failures. You add them." },
  ],
  alwaysOffLimits: [
    "bench/**",
    "src-tauri/src/charter.rs",
    "src-tauri/src/ratchet*.rs",
    "src-tauri/src/fitness*.rs",
    "src-tauri/src/rules.rs",
    "src-tauri/src/hooks.rs",
    "src-tauri/src/folders.rs",
    ".github/**",
  ],
};

const SUGGESTIONS = [
  ["Me, on my 48 GB Mac, with qwen4 and a 9B model, on everyday coding tasks.", "People running 8-9B models on 16 GB laptops."],
  ["More bench tasks passed with qwen4.", "Same pass rate in less time and fewer tokens.", "Fewer broken tool calls from qwen3.5:9b."],
  ["The unit tests, the bench score of every model I use, and the held-out tasks.", "Sleep's safety checks."],
  ["The look of the app, the plugin format, and anything that sends data off this Mac.", "No new network services; no big refactors."],
  ["6 hours a night, Sunday to Thursday, plugged in, 30 GB of disk.", "3 hours on weekend nights only."],
];

/** Partway through the honing session: two answers in. */
export const RATCHET_INTERVIEW: Ratchet = {
  projectId: "pp1",
  state: "interview",
  interview: {
    rough: "Outrein keeps getting better at finishing coding tasks with the local models I run.",
    answers: [SUGGESTIONS[0][0], SUGGESTIONS[1][0] + " And faster with qwen3.5:9b.", "", "", ""],
    suggestions: SUGGESTIONS,
  },
  charter: null,
  flags: [],
  version: 0,
  approvedVersion: null,
  approvedAt: null,
  draftedBy: null,
  updatedAt: "2026-12-16T15:00:00Z",
};

/** A drafted charter waiting for approval, with one warning. */
export const RATCHET_DRAFT: Ratchet = {
  ...RATCHET_INTERVIEW,
  state: "draft",
  interview: { ...RATCHET_INTERVIEW.interview, answers: SUGGESTIONS.map((s) => s[0]) },
  charter: {
    mission: "Outrein finishes more everyday coding tasks with local models on this Mac, in less time, without getting worse for smaller models.",
    audience: "Me, on my 48 GB Mac, with qwen4 and qwen3.5:9b, on everyday coding tasks.",
    metrics: [
      { id: "bench_pass_rate", model: "ollama::qwen4:latest", note: "13/20 now; 17/20 by the end of January.", primary: true },
      { id: "bench_pass_rate", model: "ollama::qwen3.5:9b", note: "Up from 8/20.", primary: false },
      { id: "median_seconds", model: "ollama::qwen4:latest", note: "", primary: false },
    ],
    gates: ["unit_tests", "held_out_pass_rate", "sleep_bench_safety"],
    offLimits: ["src/theme/**", "src/components/HomeView.tsx"],
    nonGoals: ["The look of the app", "Anything that sends data off this Mac"],
    lanes: ["tune", "fix"],
    budget: { hoursPerNight: 6, nights: [0, 1, 2, 3, 4], acOnly: true, diskGb: 30, models: ["ollama::qwen4:latest", "ollama::qwen3.5:9b"] },
    review: { mode: "branch", pauseAfter: 5 },
  },
  flags: [{ level: "warn", text: "\"Faster\" has no number yet. Say how much faster, or keep time as a secondary metric." }],
  version: 1,
  draftedBy: "model",
};

export const RATCHET_APPROVED: Ratchet = {
  ...RATCHET_DRAFT,
  state: "approved",
  flags: [],
  approvedVersion: 1,
  approvedAt: "2026-12-16T15:20:00Z",
};

const item = (over: Partial<BacklogItem>): BacklogItem => ({
  id: "bi",
  projectId: "pp1",
  dedupe: "x",
  title: "",
  lane: "tune",
  why: "",
  check: "",
  target: null,
  files: [],
  size: "S",
  source: "repairs",
  model: null,
  evidence: 0,
  state: "proposed",
  rank: 0,
  moved: false,
  note: null,
  createdAt: "2026-12-16T15:30:00Z",
  updatedAt: "2026-12-16T15:30:00Z",
  ...over,
});

/** A backlog after one collection and one idea of the person's. */
export const BACKLOG: Backlog = {
  items: [
    item({ id: "bi1", dedupe: "person:1", source: "person", title: "Shorter read_file output for 9B models", lane: "tune", why: "They lose the thread after two long reads.", state: "approved", rank: -100, moved: true }),
    item({ id: "bi2", dedupe: "bench:ollama::qwen3.5:9b:05-fences", source: "bench", title: "Get qwen3.5:9b to pass bench task 05-fences", lane: "fix", why: "Passed 0 of 3 runs in the last fitness run.", check: "npm run bench -- -t 05 -m ollama::qwen3.5:9b --repeat 3", target: "bench_pass_rate", model: "ollama::qwen3.5:9b", evidence: 3, rank: -88 }),
    item({ id: "bi3", dedupe: "repairs:ollama::qwen3.5:9b:invalid_json", title: "Repair invalid JSON tool calls from qwen3.5:9b", lane: "fix", why: "31 invalid json repairs in 12 runs over the last 14 days.", target: "tool_call_repairs", model: "ollama::qwen3.5:9b", evidence: 31, rank: -76 }),
    item({ id: "bi4", dedupe: "repairs:ollama::qwen4:latest:truncation", title: "Stop qwen4:latest's replies getting cut off", lane: "tune", why: "4 truncation repairs in 4 runs over the last 14 days.", target: "tool_call_repairs", model: "ollama::qwen4:latest", evidence: 4, rank: -34 }),
    item({ id: "bi5", dedupe: "person:2", source: "person", title: "Redesign the step trace", lane: "tool", why: "", files: ["src/components/StepTrace.tsx"], state: "blocked", note: "The charter doesn't allow the tool lane. Edit the charter to turn it on.", rank: -50, moved: true }),
    item({ id: "bi6", dedupe: "goal:g1", source: "goals", title: "Find out why a goal ended stuck: Make the Breakout tests pass", lane: "fix", why: "No progress in 3 turns.", check: "npm test", evidence: 1, state: "dropped", note: "The game folder had no tests then.", rank: -21 }),
  ],
  counts: { approved: 1, proposed: 3, blocked: 1, dropped: 1 },
  report: null,
};
