import type { Goal, GoalProgress, GoalSuggestions, Message } from "../api";

const entry = (turn: number, over: Partial<GoalProgress>): GoalProgress => ({
  turn,
  at: `2026-12-13T15:0${turn}:00Z`,
  checkPassed: false,
  checkCode: "101",
  checkTail:
    "running 412 tests\n…\nfailures:\n    headless::tests::list_prints_compact_json\n\ntest result: FAILED. 411 passed; 1 failed; 0 ignored",
  checkFingerprint: `fp${turn}`,
  checkSeconds: 48,
  filesChanged: 0,
  note: "",
  tokens: 0,
  seconds: 0,
  ...over,
});

const PROGRESS: GoalProgress[] = [
  entry(0, {
    note: "Baseline check before any work.",
    checkTail:
      "error[E0599]: no variant named `Json` found for enum `ListFormat`\n  --> src/headless.rs:318:22\n\nerror: could not compile `outrein` (lib test) due to 1 previous error",
    checkSeconds: 212,
  }),
  entry(1, {
    filesChanged: 2,
    commit: "4f1c2ab",
    note: "Added a --json flag to `list` and a compact printer in headless.rs. The new test still fails: the printer adds a trailing newline. Next: drop it.",
    tokens: 18_420,
    seconds: 141,
    traceId: "trace-goal-1",
  }),
  entry(2, {
    filesChanged: 1,
    commit: "9b07d3e",
    note: "Printed with serde_json::to_string instead of to_string_pretty. Unit tests pass; checking the npm side next.",
    tokens: 12_904,
    seconds: 96,
    traceId: "trace-goal-2",
    checkCode: "1",
    checkTail: "FAIL src/api.test.ts > listChats > parses compact JSON\nAssertionError: expected undefined to deeply equal [ … ]\n\nTest Files  1 failed | 61 passed (62)",
  }),
];

const BASE: Goal = {
  id: "goal-1",
  conversationId: "chat-goal",
  spec: {
    objective: "Add a --json flag to `outrein list` that prints compact JSON, with tests",
    checkCommand: "cargo test --manifest-path src-tauri/Cargo.toml && npm test",
    setupCommand: "npm ci",
    maxTurns: 20,
    maxMinutes: 60,
    maxTokens: null,
    stuckTurns: 3,
    checkTimeoutSecs: 1200,
    planFirst: true,
    selfReview: true,
    allowAsk: false,
    worktree: true,
  },
  status: "running",
  phase: "working",
  workspace: "~/Library/Application Support/com.outrein.app/worktrees/outrein-goal-add-a-json-flag-to-outrein",
  repoRoot: "/Users/me/code/outrein",
  branch: "outrein/goal-add-a-json-flag-to-outrein",
  baseBranch: "main",
  baseSha: "edf8ffe",
  commits: true,
  turns: 3,
  turnLimit: 20,
  tokens: 31_324,
  elapsedSecs: 9 * 60 + 12,
  setupDone: true,
  plan: "1. Add a `--json` flag to `list`.\n2. Print compact JSON.\n3. Test both.",
  progress: PROGRESS,
  createdAt: "2026-12-13T15:00:00Z",
  updatedAt: "2026-12-13T15:09:12Z",
};

export const GOAL_RUNNING: Goal = BASE;

export const GOAL_PASSED: Goal = {
  ...BASE,
  status: "passed",
  phase: undefined,
  reason: "The check passed after 3 turns.",
  turns: 3,
  tokens: 40_118,
  elapsedSecs: 11 * 60 + 40,
  progress: [
    ...PROGRESS,
    entry(3, {
      checkPassed: true,
      checkCode: "0",
      checkTail: "test result: ok. 413 passed; 0 failed\n\n Test Files  62 passed (62)\n      Tests  611 passed (611)",
      filesChanged: 1,
      commit: "c21e9a0",
      note: "Fixed the api test fixture to expect compact JSON. Both suites pass.",
      tokens: 8_794,
      seconds: 73,
      traceId: "trace-goal-3",
    }),
  ],
};

/** The same goal, with the turn in which it reviewed its own change. */
export const GOAL_REVIEWED: Goal = {
  ...GOAL_PASSED,
  reason: "The check passed after 4 turns. In the last one it reviewed its own change.",
  turns: 4,
  progress: [
    ...GOAL_PASSED.progress,
    entry(4, {
      checkPassed: true,
      checkCode: "0",
      checkTail: "test result: ok. 413 passed; 0 failed\n\n Test Files  62 passed (62)\n      Tests  611 passed (611)",
      note: "Read the whole change again. `outrein list` without the flag prints what it did before. Nothing to fix.",
      tokens: 6_210,
      seconds: 48,
      traceId: "trace-goal-4",
      review: true,
    }),
  ],
};

export const GOAL_SUGGESTIONS: GoalSuggestions = {
  isRepo: true,
  branch: "main",
  checks: [
    "cargo test --manifest-path src-tauri/Cargo.toml && npm test",
    "cargo test --manifest-path src-tauri/Cargo.toml",
    "npm test",
  ],
  setup: "npm ci",
};

const msg = (id: string, role: Message["role"], content: string, extra: Partial<Message> = {}): Message => ({
  id,
  conversationId: "chat-goal",
  role,
  content,
  model: role === "assistant" ? "ollama::qwen3-coder:30b" : null,
  createdAt: "2026-12-13T15:00:00Z",
  toolCalls: null,
  toolCallId: null,
  toolName: null,
  toolOk: null,
  ...extra,
});

export const GOAL_CHAT: Message[] = [
  msg(
    "g-u3",
    "user",
    "Goal turn 3 of 20. Goal: Add a --json flag to `outrein list` that prints compact JSON, with tests\n\nThe check failed (exit 1). The end of its output:\n```\nFAIL src/api.test.ts > listChats > parses compact JSON\nAssertionError: expected undefined to deeply equal [ … ]\n```\n\nProgress so far:\n- Turn 1: 2 files changed, check failed. Added a --json flag…\n- Turn 2: 1 files changed, check failed. Printed with serde_json::to_string…\n\nKeep going: fix what the check reports.",
  ),
  msg("g-a1", "assistant", "", {
    toolCalls: [{ id: "gc1", name: "read_file", arguments: { path: "src/api.test.ts" } }],
  }),
  msg("g-t1", "tool", "describe(\"listChats\", () => {\n  it(\"parses compact JSON\", () => {\n    const out = parseList(FIXTURE_PRETTY);\n…", {
    toolCallId: "gc1",
    toolName: "read_file",
    toolOk: true,
  }),
  msg("g-a2", "assistant", "", {
    toolCalls: [
      {
        id: "gc2",
        name: "search_replace",
        arguments: { path: "src/api.test.ts", old_string: "parseList(FIXTURE_PRETTY)", new_string: "parseList(FIXTURE_COMPACT)" },
      },
    ],
  }),
  msg("g-t2", "tool", "Replaced 1 occurrence in src/api.test.ts", { toolCallId: "gc2", toolName: "search_replace", toolOk: true }),
  msg("g-a3", "assistant", "", {
    toolCalls: [{ id: "gc3", name: "run_shell", arguments: { command: "npm test -- src/api.test.ts" } }],
  }),
  msg("g-t3", "tool", "exit code: 0\n--- stdout ---\n ✓ src/api.test.ts (14 tests) 31ms\n Test Files  1 passed (1)", {
    toolCallId: "gc3",
    toolName: "run_shell",
    toolOk: true,
  }),
];
