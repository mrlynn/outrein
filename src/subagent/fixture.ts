import type { Message, SubagentSettings, TraceStep } from "../api";

/** Settings as a fresh install shows them, with subagents switched on. */
export const SUBAGENT_SETTINGS: SubagentSettings = {
  enabled: true,
  agents: [
    {
      name: "explorer",
      description:
        "Read-only. Searches and reads the workspace, then reports what it found with file paths and line numbers. Use it to answer a question about the code without filling your own context.",
      instructions:
        "You can only read. Search widely, read only the parts you need, and report facts with file paths and line numbers. Do not paste whole files.",
      model: "fast",
      tools: ["list_dir", "glob", "grep", "search_code", "read_file"],
      enabled: true,
    },
    {
      name: "worker",
      description:
        "Carries out one self-contained change with the same tools you have, then reports what it changed. Give it the files, the goal and how to check the result.",
      instructions: "Make the change you were asked for and nothing else. Read a file before you edit it. Report each file you changed and how you checked it.",
      model: "heavy",
      tools: [],
      enabled: true,
    },
  ],
};

const TASK = "Find where CSV export is implemented and which function writes the header row. Report file paths and line numbers.";
const REPORT =
  "Report from subagent `explorer` (3 tool calls, 3 steps):\n\nCSV export lives in src/export.rs. `export_csv` (line 42) builds the writer; the header row is written by `write_header` at line 88, which takes the column list from `Columns::visible()` in src/columns.rs:17.";

const sub = (atMs: number, step: Omit<TraceStep, "atMs">): TraceStep => ({ atMs, ...step });

/** A chat run where the main model hands exploration to the explorer. */
export const SUBAGENT_TRACE_STEPS: TraceStep[] = [
  { kind: "system", title: "System prompt", body: "You are OpenHarness, an agent running locally on the user's Mac…", atMs: 3, durationMs: null },
  { kind: "tools", title: "Tool schemas", body: "list_dir, glob, grep, search_code, read_file, search_replace, write_file, run_shell, fetch_url, delegate", atMs: 6, durationMs: null },
  {
    kind: "model",
    title: "Model turn 1",
    body: 'delegate {"agent":"explorer","task":"' + TASK + '"}',
    atMs: 820,
    durationMs: 810,
    response: { content: "", promptEvalCount: 1460, evalCount: 52, doneReason: "stop" },
    context: { system: 640, tools: 780, history: 40, reply: 52, numCtx: 4096, promptEvalCount: 1460, truncated: false, compacted: false },
  },
  { kind: "tool_call", title: "Tool call · delegate", body: JSON.stringify({ agent: "explorer", task: TASK }, null, 2), atMs: 826, durationMs: null },
  {
    kind: "subagent",
    title: "Subagent · explorer · qwen2.5-coder:3b · reported",
    body: `Task:\n${TASK}\n\nReturned to the main agent:\n${REPORT}`,
    atMs: 4300,
    durationMs: 3460,
    children: [
      sub(2, { kind: "system", title: "System prompt", body: "You are `explorer`, a subagent of OpenHarness… You cannot see its conversation, only the task below.", durationMs: null }),
      sub(4, { kind: "tools", title: "Tool schemas", body: "list_dir, glob, grep, search_code, read_file", durationMs: null }),
      sub(620, {
        kind: "model",
        title: "Model turn 1",
        body: 'grep {"pattern":"csv","glob":"*.rs"}',
        durationMs: 610,
        response: { content: "", promptEvalCount: 420, evalCount: 20, doneReason: "stop" },
        context: { system: 150, tools: 250, history: 30, reply: 20, numCtx: 4096, promptEvalCount: 420, truncated: false, compacted: false },
      }),
      sub(660, { kind: "tool_result", title: "Tool result · grep · ok", body: "src/export.rs:42:pub fn export_csv(…\nsrc/export.rs:88:fn write_header(…", durationMs: 30 }),
      sub(1500, {
        kind: "model",
        title: "Model turn 2",
        body: 'read_file {"path":"src/export.rs","offset":40,"limit":60}',
        durationMs: 820,
        response: { content: "", promptEvalCount: 610, evalCount: 24, doneReason: "stop" },
        context: { system: 150, tools: 250, history: 210, reply: 24, numCtx: 4096, promptEvalCount: 610, truncated: false, compacted: false },
      }),
      sub(1520, { kind: "tool_result", title: "Tool result · read_file · ok", body: "40 | …\n88 | fn write_header(w: &mut Writer, cols: &Columns) {", durationMs: 10 }),
      sub(2300, { kind: "tool_result", title: "Tool result · read_file · ok", body: "17 | pub fn visible(&self) -> Vec<&Column> {", durationMs: 10 }),
      sub(3440, {
        kind: "model",
        title: "Model turn 3",
        body: REPORT.split("\n\n")[1] ?? "",
        durationMs: 1100,
        response: { content: REPORT.split("\n\n")[1] ?? "", promptEvalCount: 2280, evalCount: 70, doneReason: "stop" },
        context: { system: 150, tools: 250, history: 1810, reply: 70, numCtx: 4096, promptEvalCount: 2280, truncated: false, compacted: false },
      }),
    ],
  },
  { kind: "tool_result", title: "Tool result · delegate · ok", body: REPORT, atMs: 4310, durationMs: 3480 },
  {
    kind: "model",
    title: "Model turn 2",
    body: "Export is in src/export.rs; the header row comes from write_header (line 88).",
    atMs: 5200,
    durationMs: 880,
    response: { content: "Export is in src/export.rs; the header row comes from write_header (line 88).", promptEvalCount: 1620, evalCount: 30, doneReason: "stop" },
    context: { system: 640, tools: 780, history: 170, reply: 30, numCtx: 4096, promptEvalCount: 1620, truncated: false, compacted: false },
  },
];

/** Index of the subagent step, for opening the preview on it. */
export const SUBAGENT_STEP_INDEX = SUBAGENT_TRACE_STEPS.findIndex((step) => step.kind === "subagent");

const base = { conversationId: "sub-1", createdAt: "2026-12-12T09:00:00Z", toolCallId: null, toolName: null, toolOk: null };

/** The chat while the worker waits for approval to write a file. */
export const SUBAGENT_CHAT: Message[] = [
  { ...base, id: "su1", role: "user", content: "Add a --no-header flag to the CSV export.", model: null, toolCalls: null },
  {
    ...base,
    id: "sa1",
    role: "assistant",
    content: "",
    model: "ollama::qwen2.5-coder:7b",
    toolCalls: [
      {
        id: "d1",
        name: "delegate",
        arguments: { agent: "worker", task: "In src/export.rs, make write_header (line 88) skip the header when args.no_header is set, and add the flag to ExportArgs in src/cli.rs. Run cargo test export." },
      },
    ],
  },
];

export const SUBAGENT_ASK_ID = "w1";

export const SUBAGENT_ASK = {
  agent: "worker",
  call: {
    id: SUBAGENT_ASK_ID,
    name: "search_replace",
    arguments: { path: "src/export.rs" },
    diff: "--- a/src/export.rs\n+++ b/src/export.rs\n@@ -88,3 +88,6 @@\n fn write_header(w: &mut Writer, cols: &Columns) {\n+    if self.args.no_header {\n+        return Ok(());\n+    }\n     for col in cols.visible() {",
  },
};
