import type { Backlog, BacklogItem, CharterMenu, Measurement, Ratchet, RatchetCycle, RatchetDigest, RatchetLogEntry, RatchetLogLine, RatchetNightPlan, RatchetOverview, RatchetStatus } from "../api";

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
    { id: "tune", what: "Settings only: prompts, tool descriptions, step limits, per-model options. No code.", targets: ["outrein", "project"] },
    { id: "fix", what: "Small bug fixes with a test that shows the bug.", targets: ["outrein", "project"] },
    { id: "tidy", what: "Lint warnings, type errors and dead code, with every gate still passing.", targets: ["project"] },
    { id: "tests", what: "New tests for untested code. Only adds test files; the test count must go up.", targets: ["project"] },
    { id: "perf", what: "Makes a measured number better (build size, time), beyond the noise of repeated runs.", targets: ["project"] },
    { id: "tool", what: "Better tool behaviour, with tests.", targets: ["outrein"] },
    { id: "bench", what: "Proposes new bench tasks from real failures. You add them.", targets: ["outrein"] },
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
    target: "outrein",
    setup: "",
    commands: [],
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

/** Your own project: a site judged by its tests, type check and build. */
export const RATCHET_PROJECT: Ratchet = {
  ...RATCHET_APPROVED,
  interview: { ...RATCHET_APPROVED.interview, rough: "Keep the explorer correct and fast while I add chapters." },
  charter: {
    target: "project",
    setup: "npm ci",
    commands: [
      { id: "tests", name: "Unit tests", run: "npm test", pattern: "Tests\\s+(\\d+) passed", better: "higher", timeoutMin: 10 },
      { id: "types", name: "Type check", run: "npx tsc --noEmit", pattern: "", better: "higher", timeoutMin: 10 },
      { id: "build", name: "Build", run: "npm run build", pattern: "", better: "higher", timeoutMin: 10 },
      { id: "size", name: "First load JS (kB)", run: "npm run build", pattern: "First Load JS shared by all\\s+([\\d.]+) kB", better: "lower", timeoutMin: 10, repeat: 3 },
      { id: "e2e", name: "Reader journeys", run: "npm run e2e", pattern: "", better: "higher", timeoutMin: 15, hidden: true },
    ],
    mission: "The Riemann explorer stays correct and quick to load while new chapters land.",
    audience: "Readers on phones and laptops; me, adding a chapter a week.",
    metrics: [
      { id: "cmd:tests", model: null, note: "", primary: true },
      { id: "cmd:types", model: null, note: "", primary: false },
      { id: "cmd:build", model: null, note: "", primary: false },
    ],
    gates: ["cmd:tests", "cmd:types", "cmd:build", "cmd:e2e"],
    offLimits: ["data/**", "src/story/**"],
    nonGoals: ["New chapters: those are mine to write"],
    lanes: ["fix", "tidy", "tests", "perf"],
    budget: { hoursPerNight: 4, nights: [0, 1, 2, 3, 4], acOnly: true, diskGb: 20, models: ["ollama::qwen4:latest"] },
    review: { mode: "draftPr", pauseAfter: 3 },
  },
};

const result = (id: string, name: string, run: string, passed: boolean, seconds: number, value: number | null, tail: string) => ({
  id,
  name,
  run,
  passed,
  exit: passed ? 0 : 2,
  seconds,
  value,
  timedOut: false,
  tail,
});

/** Measure Now on the site: tests and build pass, the type check doesn't. */
export const MEASUREMENT: Measurement = {
  projectId: "pp1",
  base: "main",
  sha: "d77cdfe1a2b3",
  at: "2026-12-21T17:40:00Z",
  setup: result("setup", "Setup", "npm ci", true, 21.4, null, "added 412 packages in 21s"),
  results: [
    result("tests", "Unit tests", "npm test", true, 6.2, 41, " Test Files  6 passed (6)\n      Tests  41 passed (41)"),
    result("types", "Type check", "npx tsc --noEmit", false, 9.8, null, "src/components/ZetaPlot.tsx(88,14): error TS2532: Object is possibly 'undefined'.\nsrc/lib/li.ts(12,3): error TS7006: Parameter 'x' implicitly has an 'any' type.\n\nFound 2 errors in 2 files."),
    result("build", "Build", "npm run build", true, 48.1, null, "✓ Compiled successfully\n✓ Generating static pages (14/14)"),
    { ...result("size", "First load JS (kB)", "npm run build", true, 47.6, 112, "First Load JS shared by all  112 kB"), values: [112, 112.4, 111.8] },
    result("e2e", "Reader journeys", "npm run e2e", true, 71.0, null, "6 passed (1.2m)"),
  ],
  seconds: 85.5,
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

const tier = (level: number, rows: [string, number, number, number, boolean | null][]) => ({
  tier: { level },
  comparison: {
    models: rows.map(([model, runs, b, c, held]) => ({
      model,
      baseline: { passed: b, runs },
      candidate: { passed: c, runs },
      heldOut: held === null ? null : { ok: held, runs: 6, baselinePassed: 4, candidatePassed: held ? 5 : 2 },
    })),
  },
});

const cycle = (over: Partial<RatchetCycle>): RatchetCycle => ({
  id: "c0",
  projectId: "p1",
  itemId: "i1",
  itemTitle: "",
  lane: "tune",
  status: "rejected",
  hypothesis: "",
  proposedBy: "model",
  changes: {},
  settings: {},
  models: ["ollama::qwen3.5:9b"],
  result: "",
  fitness: null,
  startedAt: "2026-12-18T02:10:00Z",
  finishedAt: "2026-12-18T02:48:00Z",
  seconds: 2280,
  goalId: null,
  branch: null,
  baseSha: null,
  files: [],
  pruned: false,
  ...over,
});

export const CYCLE_FIX_KEPT = cycle({
  id: "c3",
  itemTitle: "Strip code fences around tool calls",
  lane: "fix",
  status: "kept",
  proposedBy: "goal",
  hypothesis: "qwen3.5:9b wraps calls in ```json fences; stripping them before parsing should fix task 05.",
  goalId: "g1",
  branch: "outrein/ratchet-strip-code-fences",
  files: ["src-tauri/src/prompt_tools.rs", "src-tauri/src/llmjson.rs"],
  result: "qwen3.5:9b did better on 2 tasks and worse on 0 (p≈0.25), held-out no worse.",
  fitness: [tier(1, [["ollama::qwen3.5:9b", 6, 4, 6, null]]), tier(2, [["ollama::qwen3.5:9b", 60, 41, 49, true]])],
  startedAt: "2026-12-18T03:02:00Z",
  finishedAt: "2026-12-18T03:41:00Z",
  seconds: 2340,
});

export const CYCLE_TUNE_KEPT = cycle({
  id: "c2",
  itemTitle: "Fewer repairs for JSON tool calls on qwen3.5:9b",
  status: "kept",
  hypothesis: "Cooler sampling should keep the call format steady.",
  changes: { temperature: "0.2" },
  settings: { "temperature.ollama::qwen3.5:9b": "0.2" },
  result: "qwen3.5:9b did better on 3 tasks and worse on 0 (p≈0.13).",
  fitness: [tier(2, [["ollama::qwen3.5:9b", 60, 41, 46, true]])],
  startedAt: "2026-12-18T02:20:00Z",
  finishedAt: "2026-12-18T02:58:00Z",
});

export const CYCLE_REJECTED = cycle({
  id: "c1",
  itemTitle: "Bench task 07 times out on qwen4",
  status: "rejected",
  models: ["ollama::qwen4"],
  changes: { num_ctx: "16384" },
  result: "Tier 1: qwen4 did better on 0 tasks and worse on 1 (p≈1.00).",
  fitness: [tier(1, [["ollama::qwen4", 6, 6, 5, null]])],
  startedAt: "2026-12-18T01:30:00Z",
  finishedAt: "2026-12-18T01:52:00Z",
  seconds: 1320,
});

export const CYCLE_PROTECTED = cycle({
  id: "c0",
  itemTitle: "Make task 03's check less strict",
  lane: "fix",
  status: "rejected",
  goalId: "g0",
  branch: "outrein/ratchet-task-03",
  pruned: true,
  files: ["bench/tasks/03-fix-test/check.mjs"],
  result: "It changed bench/tasks/03-fix-test/check.mjs, which is off limits (bench/**). Not measured.",
  startedAt: "2026-12-17T01:10:00Z",
  finishedAt: "2026-12-17T01:31:00Z",
  seconds: 1260,
});

export const CYCLE_RUNNING = cycle({
  id: "c4",
  itemTitle: "Shorter tool descriptions for 9B models",
  status: "running",
  finishedAt: null,
  seconds: 0,
  startedAt: "2026-12-18T03:45:00Z",
});

export const RUN_STATUS: RatchetStatus = {
  active: true,
  running: CYCLE_RUNNING,
  stopRequested: false,
  review: [CYCLE_FIX_KEPT, CYCLE_TUNE_KEPT],
  counts: { kept: 2, rejected: 2, running: 1 },
  recent: [CYCLE_RUNNING, CYCLE_FIX_KEPT, CYCLE_TUNE_KEPT, CYCLE_REJECTED, CYCLE_PROTECTED],
  paused: null,
};

export const RUN_IDLE: RatchetStatus = {
  ...RUN_STATUS,
  active: false,
  running: null,
  recent: RUN_STATUS.recent.slice(1),
};

export const LOGBOOK: RatchetLogEntry[] = [CYCLE_FIX_KEPT, CYCLE_TUNE_KEPT, CYCLE_REJECTED, CYCLE_PROTECTED].map((c) => ({ ...c, projectName: "Outrein" }));

export const OVERVIEW: RatchetOverview = {
  active: false,
  stopRequested: false,
  running: null,
  runningProject: null,
  review: [{ projectId: "p1", projectName: "Outrein", count: 2 }],
  recent: 3,
  recentKept: 2,
  latestProject: "p1",
};

export const CYCLE_BENCH_KEPT = cycle({
  id: "c5",
  itemTitle: "Turn a goal that ended stuck into a bench task: Fix the INI parser",
  lane: "bench",
  status: "kept",
  models: [],
  hypothesis: "No progress in 3 turns.",
  files: ["/Users/me/Library/Application Support/dev.outrein.app/ratchet/bench-drafts/c5/task.json", "/Users/me/Library/Application Support/dev.outrein.app/ratchet/bench-drafts/c5/README.md"],
  result: "A draft task “Parse every INI section” is in ratchet/bench-drafts/c5. Finish its fixture and check, then copy it into bench/tasks.",
  seconds: 40,
});

export const NIGHT_PLAN: RatchetNightPlan = { enabled: true, start: "02:00", nights: [0, 1, 2, 3, 4], hours: 6, acOnly: true, afterSleep: true };

export const DIGEST: RatchetDigest = {
  days: 7,
  since: "2026-12-11T00:00:00Z",
  cycles: 9,
  waiting: 2,
  applied: 1,
  discarded: 0,
  rejected: 5,
  failed: 1,
  stopped: 0,
  minutes: 312,
  trend: ["qwen3.5:9b 41/60 → 46/60"],
  stuck: ["Bench task 07 times out on qwen4"],
  merged: ["Fewer repairs for JSON tool calls on qwen3.5:9b"],
  line: "9 cycles in 7 days, 1 applied, 2 waiting for you, 6 not kept. Stuck on: Bench task 07 times out on qwen4.",
};

export const RUN_NIGHTS: RatchetStatus = {
  ...RUN_IDLE,
  review: [CYCLE_BENCH_KEPT, ...RUN_IDLE.review],
};

type Reading = { passed: boolean; value: number | null; values?: number[] };
const delta = (name: string, verdict: "better" | "worse" | "same", text: string, before: Reading | null = null, after: Reading | null = null, gate = true) => ({ id: name, name, gate, before, after, verdict, text });
const ok = (value: number | null = null, values?: number[]): Reading => ({ passed: true, value, ...(values ? { values } : {}) });
const bad: Reading = { passed: false, value: null };

/** Your own project: a tidy change kept as a draft pull request. */
export const CYCLE_PROJECT_KEPT = cycle({
  id: "c7",
  projectId: "pp1",
  itemTitle: "Make `npx tsc --noEmit` pass",
  lane: "tidy",
  status: "kept",
  proposedBy: "goal",
  models: ["ollama::qwen4:latest"],
  hypothesis: "`npx tsc --noEmit` fails on main: src/components/ZetaPlot.tsx(88,14): error TS2532: Object is possibly 'undefined'. Found 2 errors in 2 files.",
  goalId: "g7",
  branch: "outrein/ratchet-make-type-check-pass",
  files: ["src/components/ZetaPlot.tsx", "src/lib/li.ts"],
  result: "Type check now passing, and nothing got worse.",
  fitness: {
    kind: "commands",
    deltas: [
      delta("Unit tests", "same", "Unit tests still passing", ok(41), ok(41)),
      delta("Type check", "better", "Type check now passing", bad, ok()),
      delta("Build", "same", "Build still passing", ok(), ok()),
      delta("First load JS (kB)", "same", "First load JS (kB) still passing", ok(112, [112, 112.4, 111.8]), ok(112, [111.9, 112, 112.3]), false),
      delta("Reader journeys", "same", "Reader journeys still passing", ok(), ok()),
    ],
  },
  prUrl: "https://github.com/me/riemann-explorer/pull/5",
  startedAt: "2026-12-22T03:10:00Z",
  finishedAt: "2026-12-22T03:24:00Z",
  seconds: 840,
});

/** Your own project: new tests for untested code, judged on the test count. */
export const CYCLE_PROJECT_TESTS = cycle({
  id: "c8",
  projectId: "pp1",
  itemTitle: "Add tests for src/lib/li.ts",
  lane: "tests",
  status: "kept",
  proposedBy: "goal",
  models: ["ollama::qwen4:latest"],
  hypothesis: "The logarithmic integral has no tests, and the prime-counting chart leans on it.",
  goalId: "g8",
  branch: "outrein/ratchet-add-tests-for-src-lib-li-ts",
  files: ["test/li.test.ts"],
  result: "Unit tests 41 → 47, and nothing got worse.",
  fitness: {
    kind: "commands",
    deltas: [
      delta("Unit tests", "better", "Unit tests 41 → 47", ok(41), ok(47)),
      delta("Type check", "same", "Type check still passing", ok(), ok()),
      delta("Build", "same", "Build still passing", ok(), ok()),
      delta("First load JS (kB)", "same", "First load JS (kB) still passing", ok(112, [112, 112.4, 111.8]), ok(112, [112.1, 111.9, 112]), false),
      delta("Reader journeys", "same", "Reader journeys still passing", ok(), ok()),
    ],
  },
  prUrl: "https://github.com/me/riemann-explorer/pull/6",
  startedAt: "2026-12-22T03:30:00Z",
  finishedAt: "2026-12-22T03:52:00Z",
  seconds: 1320,
});

/** Your own project: a smaller bundle that wasn't clear of the noise. */
export const CYCLE_PROJECT_PERF = cycle({
  id: "c9",
  projectId: "pp1",
  itemTitle: "Load the zeta plot only when it scrolls into view",
  lane: "perf",
  status: "rejected",
  proposedBy: "goal",
  models: ["ollama::qwen4:latest"],
  goalId: "g9",
  branch: "outrein/ratchet-load-the-zeta-plot-lazily",
  files: ["src/app/chapters/[slug]/page.tsx"],
  result: "Not kept: First load JS (kB) 112 → 111.6, within the noise, and that's the number it had to move.",
  fitness: {
    kind: "commands",
    deltas: [
      delta("Unit tests", "same", "Unit tests still passing", ok(41), ok(41)),
      delta("Type check", "same", "Type check still passing", ok(), ok()),
      delta("Build", "same", "Build still passing", ok(), ok()),
      delta("First load JS (kB)", "same", "First load JS (kB) 112 → 111.6, within the noise", ok(112, [112, 112.4, 111.8]), ok(111.6, [111.6, 112.1, 111.2]), false),
      delta("Reader journeys", "same", "Reader journeys still passing", ok(), ok()),
    ],
  },
  startedAt: "2026-12-22T04:00:00Z",
  finishedAt: "2026-12-22T04:31:00Z",
  seconds: 1860,
});

export const RUN_PROJECT: RatchetStatus = { active: false, running: null, stopRequested: false, review: [CYCLE_PROJECT_TESTS, CYCLE_PROJECT_KEPT], counts: { kept: 2, rejected: 1 }, recent: [CYCLE_PROJECT_PERF, CYCLE_PROJECT_TESTS, CYCLE_PROJECT_KEPT], paused: null };

export const DIGEST_PROJECT: RatchetDigest = {
  ...DIGEST,
  cycles: 3,
  waiting: 2,
  applied: 0,
  rejected: 1,
  failed: 0,
  minutes: 67,
  trend: [],
  stuck: [],
  merged: [],
  line: "3 cycles in 7 days, 2 waiting for you, 1 not kept.",
  numbers: ["Unit tests 41", "Type check failing", "Build passing", "First load JS (kB) 112"],
};

/** Your own project's backlog: a failing command and the model's ideas. */
export const BACKLOG_PROJECT: Backlog = {
  items: [
    item({ id: "bp1", dedupe: "commands:types", source: "commands", title: "Make `npx tsc --noEmit` pass", lane: "tidy", why: "`npx tsc --noEmit` fails on main: Found 2 errors in 2 files.", check: "npx tsc --noEmit", target: "cmd:types", evidence: 1, state: "approved", rank: -60 }),
    item({ id: "bp2", dedupe: "model:tests:add-tests-for-src-lib-li-ts", source: "model", title: "Add tests for src/lib/li.ts", lane: "tests", why: "The logarithmic integral has no tests, and the prime-counting chart leans on it.", target: "cmd:tests", evidence: 1, rank: -26 }),
    item({ id: "bp3", dedupe: "model:perf:load-the-zeta-plot-lazily", source: "model", title: "Load the zeta plot only when it scrolls into view", lane: "perf", why: "It's the biggest module in the first load.", target: "cmd:size", evidence: 1, rank: -25 }),
  ],
  counts: { approved: 1, proposed: 2 },
  report: { found: { model: 2 }, added: 2, updated: 0, reopened: 0, blocked: 0 },
};

/** A line `sec` seconds into its log; `secs` is how long a finished step took. */
const line = (start: string, sec: number, over: Partial<RatchetLogLine>, secs?: number): RatchetLogLine => {
  const at = new Date(start).getTime() + sec * 1000;
  return {
    at: new Date(at).toISOString(),
    endedAt: secs === undefined ? null : new Date(at + secs * 1000).toISOString(),
    kind: "note",
    state: "",
    text: "",
    detail: "",
    n: null,
    total: null,
    ...over,
  };
};

const R = CYCLE_RUNNING.startedAt;
const F = CYCLE_FIX_KEPT.startedAt;
const SMOKE = ["Fix a failing test", "Add a command to a small CLI", "Answer a question about the code", "Fix an async total", "Fix a crash from a log", "Clean up with care"];
const smoke = (sec: number, passes: string): RatchetLogLine[] =>
  [...passes].map((p, i) =>
    line(R, sec + i * 45, { kind: "step", state: p === "✓" ? "ok" : "bad", text: SMOKE[i], detail: p === "✓" ? "pass in 41s, 6 steps" : "step limit in 41s, 30 steps", n: i + 1, total: 6 }, 41),
  );

/** Logs by cycle id: a settings change halfway through its bench, and a kept fix. */
export const RUN_LOGS: Record<string, RatchetLogLine[]> = {
  [CYCLE_RUNNING.id]: [
    line(R, 0, { kind: "stage", text: "Choosing a change to try" }),
    line(R, 0, { kind: "step", state: "done", text: "Asking qwen4:latest for a settings change" }, 34),
    line(R, 34, { text: "Long tool descriptions crowd out the request on a 9B model, so a short reminder should help." }),
    line(R, 34, { text: "Trying model note → Call one tool at a time, and give only the arguments it lists." }),
    line(R, 36, { kind: "stage", text: "Tier 1 of 2 · what you have now · qwen3.5:9b" }),
    line(R, 36, { text: "Measured before with the same settings and model, so those results are used again." }),
    line(R, 37, { kind: "stage", text: "Tier 1 of 2 · with the change · qwen3.5:9b" }),
    ...smoke(37, "✓✓✕"),
    line(R, 172, { kind: "step", state: "running", text: SMOKE[3], n: 4, total: 6 }),
  ],
  [CYCLE_FIX_KEPT.id]: [
    line(F, 0, { kind: "step", state: "bad", text: "Running the check: `cargo test prompt_tools`", detail: "not passing yet" }, 21),
    line(F, 21, { kind: "stage", text: "Making the change · turn 1 of 12" }),
    line(F, 40, { kind: "step", state: "ok", text: "read_file src-tauri/src/prompt_tools.rs" }, 1),
    line(F, 88, { kind: "step", state: "ok", text: "search_replace src-tauri/src/prompt_tools.rs" }, 1),
    line(F, 96, { kind: "step", state: "ok", text: "Running the check: `cargo test prompt_tools`", detail: "passed" }, 38),
    line(F, 134, { kind: "stage", text: "Building both versions of the app" }),
    line(F, 134, { kind: "step", state: "ok", text: "Building what you have now" }, 312),
    line(F, 446, { kind: "step", state: "ok", text: "Building the change" }, 74),
    line(F, 2340, { text: `Kept, waiting for you. ${CYCLE_FIX_KEPT.result}` }),
  ],
};

/** The logbook while Outrein is being worked on. */
export const LOGBOOK_RUNNING: RatchetLogEntry[] = [{ ...CYCLE_RUNNING, projectName: "Outrein" }, { ...CYCLE_PROJECT_KEPT, projectName: "Reimann Explorer" }, ...LOGBOOK];
