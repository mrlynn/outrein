import type { Message } from "../api";
import { editedFile, savedFile } from "../components/ToolCallCard";
import { fileVersions, isPanelFile, kindOf, samePath, type ArtifactKind } from "./artifacts";

/** Something a turn made, to show under its answer. */
export interface MadeFile {
  path: string;
  kind: ArtifactKind;
  /** The text as the turn left it. Empty for an image. */
  content: string;
  /** The pictures an image tool returned. */
  images: string[];
}

/** More text files than this is a piece of work, listed by name rather than shown. */
const MAX_TEXTS = 3;
/** Longer texts stay in their file, one click away. */
const MAX_CHARS = 200_000;
/** A reply that has this share of a file's lines already shows it. */
const TOLD = 0.6;

const lineKeys = (text: string) =>
  text
    .split("\n")
    .map((line) => line.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ""))
    .filter(Boolean);

/** True when the reply already has the file's text, perhaps as a list or a code block. */
export function isTold(content: string, reply: string): boolean {
  const lines = lineKeys(content);
  const said = new Set(lineKeys(reply));
  return lines.length > 0 && lines.filter((line) => said.has(line)).length >= lines.length * TOLD;
}

/**
 * What the turn at `messages[start..end]` made that its answer should show:
 * every picture and drawing, and the texts it wrote when there are only a few.
 * In a chat with no folder, a text it changed counts too: the text is what
 * the person asked for, not a project they already have open.
 */
export function madeInTurn(messages: Message[], start: number, end: number, reply: string, scratch: boolean): MadeFile[] {
  const results = new Map<string, Message>();
  const turn = messages.slice(start, end + 1);
  for (const m of turn) if (m.role === "tool" && m.toolCallId) results.set(m.toolCallId, m);

  const touched: { path: string; written: boolean; images: string[] }[] = [];
  for (const m of turn) {
    for (const call of m.toolCalls ?? []) {
      const result = results.get(call.id);
      const saved = savedFile(call, result);
      const path = saved ?? editedFile(call, result);
      if (!path) continue;
      const at = touched.findIndex((f) => samePath(f.path, path));
      const before = at >= 0 ? touched.splice(at, 1)[0] : undefined;
      const images = call.name === "write_file" || call.name === "search_replace" ? [] : (result?.images ?? []);
      touched.push({ path, written: !!saved || !!before?.written, images });
    }
  }

  const upToHere = messages.slice(0, end + 1);
  const isVisual = (path: string) => ["image", "svg"].includes(kindOf({ path }));
  const texts = touched.filter((f) => !isVisual(f.path)).length;
  const out: MadeFile[] = [];
  for (const { path, written, images } of touched) {
    if (images.length) {
      out.push({ path, kind: "image", content: "", images });
      continue;
    }
    if (!isPanelFile(path)) continue;
    if (!isVisual(path) && (texts > MAX_TEXTS || !(written || scratch))) continue;
    const versions = fileVersions(upToHere, path);
    const content = versions[versions.length - 1]?.content ?? "";
    if (!content.trim() || content.length > MAX_CHARS || isTold(content, reply)) continue;
    out.push({ path, kind: kindOf({ path }, content), content, images: [] });
  }
  return out;
}

/** The step that makes an assistant someone asked for in a chat (`STEP` in maker.rs). */
export const ASSISTANT_STEP = "create_assistant";

/** The ids of the assistants made in these messages, which each step's result ends its name with. */
export function assistantsMade(messages: Message[]): string[] {
  return messages.flatMap((m) => {
    if (m.role !== "tool" || m.toolName !== ASSISTANT_STEP || !m.toolOk) return [];
    return /\[([^\]\s]+)\]/.exec(m.content)?.[1] ?? [];
  });
}

/** The tools that move many emails at once (connect/gmail.rs). */
const MAIL_STEPS = ["Gmail__archive_emails", "Gmail__trash_emails"];

/** The ids of the moves out of the inbox in these messages, also of one that broke off half way. */
export function mailMoved(messages: Message[]): string[] {
  return messages.flatMap((m) => (m.role === "tool" && MAIL_STEPS.includes(m.toolName ?? "") ? (/\[([0-9a-f-]{36})\]$/.exec(m.content.trim())?.[1] ?? []) : []));
}

/** The step that answers "What needs me?" (`STEP` in roost/ask.rs). */
export const NEEDS_STEP = "what_needs_you";

/** The newest answer to it. Only that one shows what waits now. */
export const lastNeedsStep = (messages: Message[]): number => messages.reduce((last, m, i) => (m.role === "tool" && m.toolName === NEEDS_STEP && m.toolOk ? i : last), -1);
