import type { RunSummary, TraceStep, TraceView } from "../api";
import { SUBAGENT_TRACE_STEPS } from "../subagent/fixture";

const WINDOW = 16_384;

function turn(n: number, start: number, seconds: number, prompt: number, reply: number, body: string, compacted = false): TraceStep {
  return {
    kind: "model",
    title: `Model turn ${n}`,
    body,
    atMs: (start + seconds) * 1000,
    durationMs: seconds * 1000,
    response: { content: "", promptEvalCount: prompt, evalCount: reply, doneReason: "stop" },
    context: { system: 640, tools: 780, history: prompt - 1420, reply, numCtx: WINDOW, promptEvalCount: prompt, truncated: false, compacted },
  };
}

function step(kind: string, title: string, end: number, body: string, seconds: number | null = null, more: Partial<TraceStep> = {}): TraceStep {
  return { kind, title, body, atMs: end * 1000, durationMs: seconds == null ? null : seconds * 1000, ...more };
}

const EXPLORER = SUBAGENT_TRACE_STEPS.find((item) => item.kind === "subagent")?.children ?? [];
const FAILED = "error[E0609]: no field `no_header` on type `ExportArgs`";
const EDIT = 'search_replace {"path":"src/export.rs", …}';
const TEST = 'run_shell {"command":"cargo test export"}';

/** A longer run with a subagent, a repair, a wait, two failures and a git commit. */
export const TRAIL_STEPS: TraceStep[] = [
  step("system", "System prompt", 0.003, "You are Outrein, an agent running locally on the user's Mac…"),
  step("tools", "Tool schemas", 0.006, "list_dir, glob, grep, read_file, search_replace, run_shell, delegate"),
  turn(1, 0.01, 4.2, 1460, 52, 'delegate {"agent":"explorer","task":"Find where the CSV header row is written."}'),
  step("subagent", "Subagent · explorer · qwen2.5-coder:3b · reported", 16.9, "The header row is written by write_header, src/export.rs line 88.", 12.6, {
    children: EXPLORER.map((item) => ({ ...item, atMs: item.atMs * 3.6, durationMs: item.durationMs == null ? null : item.durationMs * 3.6 })),
  }),
  step("tool_result", "Tool result · delegate · ok", 16.95, "Report from subagent `explorer`.", 12.65),
  turn(2, 17, 4.8, 1900, 60, 'read_file {"path":"src/export.rs"}'),
  step("tool_result", "Tool result · read_file · ok", 21.9, "88 | fn write_header(w: &mut Writer, cols: &Columns) {", 0.1),
  turn(3, 22, 5.5, 4300, 210, EDIT),
  step("repair", "Repair · Invalid JSON", 27.5, "The harness did not run this call. It sent the error back so the model can try again."),
  turn(4, 27.6, 4.8, 4700, 220, EDIT),
  step("git", "New branch no-header-flag", 32.4, "Branched from main before the first edit."),
  step("permission", "Allowed once", 41.2, "search_replace src/export.rs", 8.8),
  step("tool_result", "Tool result · search_replace · ok", 41.3, "Edited src/export.rs", 0.1),
  turn(5, 41.4, 3.2, 5200, 40, TEST),
  step("tool_result", "Tool result · run_shell · failed", 55.1, FAILED, 10.5),
  turn(6, 55.2, 6.8, 9800, 260, EDIT),
  step("tool_result", "Tool result · search_replace · ok", 62.1, "Edited src/export.rs", 0.1),
  turn(7, 62.2, 2.8, 10_300, 40, TEST),
  step("tool_result", "Tool result · run_shell · failed", 71, FAILED, 6),
  turn(8, 71.1, 5, 14_100, 260, 'read_file {"path":"src/cli.rs"}'),
  step("tool_result", "Tool result · read_file · ok", 76.2, "12 | pub struct ExportArgs {", 0.1),
  turn(9, 76.6, 9, 7600, 300, 'search_replace {"path":"src/cli.rs", …}', true),
  step("tool_result", "Tool result · search_replace · ok", 85.7, "Edited src/cli.rs", 0.1),
  turn(10, 85.8, 2.2, 8000, 40, TEST, true),
  step("tool_result", "Tool result · run_shell · ok", 95.4, "test result: ok. 14 passed; 0 failed", 7.4),
  step("git", "Committed 3f2a91c", 95.6, "Add --no-header to the CSV export"),
  turn(11, 95.7, 6.4, 9300, 150, "Added --no-header. write_header now skips the row when the flag is set, and 14 export tests pass.", true),
  step("check", "Self-check: kept the answer", 106.3, "The model compared its answer with the request and found nothing to fix.", 4.2),
  step("completion", "Run outcome", 106.4, "Run finished · configured check passed."),
];

export const TRAIL_TRACE: TraceView = {
  id: "trail",
  conversationId: "chat-trail",
  source: "chat",
  title: "Add a --no-header flag to the CSV export",
  model: "qwen2.5-coder:7b",
  createdAt: "2026-12-11T08:20:00Z",
  origin: "recorded",
  replayable: false,
  steps: TRAIL_STEPS,
};

export const TRAIL_RUN: RunSummary = {
  id: TRAIL_TRACE.id,
  kind: "chat",
  title: TRAIL_TRACE.title,
  subtitle: "qwen2.5-coder:7b",
  createdAt: TRAIL_TRACE.createdAt,
};
