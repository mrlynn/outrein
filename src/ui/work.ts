/** One line that sums up an agent turn's tool work, for the folded trace. */

import type { Message } from "../api";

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
  if (other) parts.push(`used ${plural(other, "tool")}`);
  return { text: parts.join(", ") || `${plural(steps, "step")}`, steps, failed };
}
