/** One line that sums up an agent turn's tool work, for the folded trace. */

import type { Message, ToolCall } from "../api";

const READ = new Set(["read_file"]);
const LOOK = new Set(["list_dir", "glob", "grep", "search_code"]);
const EDIT = new Set(["write_file", "search_replace"]);
const RUN = new Set(["run_shell"]);
const WEB = new Set(["web_search", "fetch_url"]);
const IMAGE = new Set(["image_generate", "image_edit", "transform_image"]);

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** "41s", "2m 5s", "1h 3m". */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 ? `${m}m ${s % 60}s` : `${m}m`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h}h ${m % 60}m` : `${h}h`;
}

/** Distinct paths an edit or read touched, so reading one file twice counts once. */
function pathOf(args: Record<string, unknown>): string | null {
  const p = args.path ?? args.file ?? args.file_path;
  return typeof p === "string" ? p : null;
}

export interface WorkSummary {
  /** e.g. "read 3 files, edited 2, ran 2 commands" */
  text: string;
  steps: number;
  failed: number;
}

/** Sums up the tool calls in `messages` (one turn's assistant and tool messages). */
export function summarizeWork(messages: Message[]): WorkSummary {
  const read = new Set<string>();
  const edited = new Set<string>();
  let looked = 0;
  let ran = 0;
  let web = 0;
  let images = 0;
  let delegated = 0;
  let assistants = 0;
  let roost = false;
  let other = 0;
  let steps = 0;
  for (const m of messages) {
    for (const call of m.toolCalls ?? []) {
      steps += 1;
      const name = call.name;
      const path = pathOf(call.arguments ?? {});
      if (READ.has(name)) read.add(path ?? `#${steps}`);
      else if (EDIT.has(name)) edited.add(path ?? `#${steps}`);
      else if (LOOK.has(name)) looked += 1;
      else if (RUN.has(name)) ran += 1;
      else if (WEB.has(name)) web += 1;
      else if (IMAGE.has(name)) images += 1;
      else if (name === "delegate") delegated += 1;
      else if (name === "create_assistant") assistants += 1;
      else if (name === "what_needs_you") roost = true;
      else if (name !== "load_skill") other += 1;
    }
  }
  const failed = messages.filter((m) => m.role === "tool" && m.toolOk === false).length;
  const parts: string[] = [];
  if (read.size) parts.push(`read ${plural(read.size, "file")}`);
  if (looked) parts.push(looked === 1 ? "searched once" : `searched ${looked} times`);
  // "read 3 files, edited 2" reads well; anywhere else, say "files".
  if (edited.size) parts.push(read.size ? `edited ${edited.size}` : `edited ${plural(edited.size, "file")}`);
  if (ran) parts.push(`ran ${plural(ran, "command")}`);
  if (web) parts.push(`looked up ${plural(web, "page")}`);
  if (images) parts.push(`made ${plural(images, "image")}`);
  if (delegated) parts.push(`delegated ${plural(delegated, "task")}`);
  if (assistants) parts.push("worked out an assistant");
  if (roost) parts.push("looked at Roost");
  if (other) parts.push(`used ${plural(other, "tool")}`);
  return { text: parts.join(", ") || `${plural(steps, "step")}`, steps, failed };
}

function short(text: string, max = 60): string {
  const one = text.replace(/\s+/g, " ").trim();
  return one.length > max ? `${one.slice(0, max - 1)}…` : one;
}

function relPath(p: string): string {
  // Workspace-relative paths read best; absolute ones keep their last parts.
  if (!p.startsWith("/")) return p;
  const parts = p.split("/").filter(Boolean);
  return parts.length > 3 ? `…/${parts.slice(-3).join("/")}` : p;
}

/** A tool call as a few words of plain English: "Reading src/game.js". */
export function describeCall(call: ToolCall): string {
  const args = call.arguments ?? {};
  const path = pathOf(args);
  const str = (k: string) => (typeof args[k] === "string" ? (args[k] as string) : "");
  switch (call.name) {
    case "read_file":
      return path ? `Reading ${relPath(path)}` : "Reading a file";
    case "list_dir":
      return path && path !== "." ? `Looking in ${relPath(path)}` : "Looking at the project's files";
    case "glob":
      return str("pattern") ? `Finding files like ${short(str("pattern"), 40)}` : "Finding files";
    case "grep":
    case "search_code":
      return str("pattern") || str("query") ? `Searching for “${short(str("pattern") || str("query"), 40)}”` : "Searching the code";
    case "write_file":
      return path ? `Writing ${relPath(path)}` : "Writing a file";
    case "search_replace":
      return path ? `Editing ${relPath(path)}` : "Editing a file";
    case "run_shell":
      return str("command") ? `Running ${short(str("command"))}` : "Running a command";
    case "web_search":
      return str("query") ? `Searching the web for “${short(str("query"), 40)}”` : "Searching the web";
    case "past_chats":
      return str("chat") ? "Rereading an earlier chat" : str("query") ? `Looking back for “${short(str("query"), 40)}”` : "Looking back at earlier chats";
    case "fetch_url":
      return str("url") ? `Reading ${short(str("url"), 50)}` : "Reading a web page";
    case "image_generate":
      return "Making an image";
    case "image_edit":
    case "transform_image":
      return "Changing an image";
    case "delegate":
      return "Handing a task to a helper";
    case "load_skill":
      return "Loading a skill";
    case "analyze_meter":
      return "Checking the rhythm";
    case "set_poem_intent":
      return "Saving the poem's intent";
    case "set_poem_form":
      return "Saving the poem's form";
    case "build_stanza_map":
      return "Saving the stanza map";
    case "propose_arc_edits":
      return "Proposing arc edits";
    case "apply_edit":
      return "Applying an edit";
    case "export_poem":
      return "Exporting the poem";
    case "save_stage_result":
      return "Saving this stage";
    case "skip_stage":
      return "Moving to the next stage";
    default:
      return `Using ${call.name}`;
  }
}

function pendingCall(turn: Message[]) {
  const results = new Set(turn.filter((m) => m.role === "tool").map((m) => m.toolCallId));
  const lastAssistant = [...turn].reverse().find((m) => m.role === "assistant");
  return lastAssistant?.toolCalls?.find((c) => !results.has(c.id));
}

/**
 * What a running turn is doing now, from its messages so far (assistant and
 * tool messages after the user's message): the call waiting on its result,
 * or the step it is on while the model decides what to do next.
 */
export function liveStatus(turn: Message[], maxSteps?: number | null): string {
  const pending = pendingCall(turn);
  let steps = 0;
  for (const m of turn) steps += m.toolCalls?.length ?? 0;
  let text: string;
  if (pending) text = describeCall(pending);
  else if (steps > 0) text = "Deciding what to do next";
  else return "Thinking";
  const count = maxSteps ? `step ${steps} of ${maxSteps}` : `step ${steps}`;
  const near = maxSteps && maxSteps - steps <= 3 && maxSteps - steps >= 0 ? " · wrapping up" : "";
  return `${text} · ${count}${near}`;
}

/** Match the illustration to the same outstanding call as the status text. */
export function livePip(turn: Message[]) {
  const call = pendingCall(turn);
  if (!call) return "thinking";
  if (LOOK.has(call.name) || call.name === "web_search" || call.name === "past_chats") return "search";
  switch (call.name) {
    case "read_file":
    case "fetch_url":
    case "load_skill":
      return "journal";
    case "delegate":
      return "subagents";
    case "write_file":
      return "project";
    default:
      return "working";
  }
}
