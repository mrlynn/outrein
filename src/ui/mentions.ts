/** `@` mentions in the message box: what is being typed, what the text names, and reading it. */

import type { Attachment, MentionHit, Profile } from "../api";
import type { RecipeInfo } from "../recipes/types";
import { MAX_FILES } from "./files";

export type MentionKind = "assistant" | "file" | "folder" | "project" | "recipe" | "chat";

export interface MentionItem {
  kind: MentionKind;
  /** The assistant's or recipe's id, or the path. "" is Pip. */
  id: string;
  label: string;
  detail: string;
  /** What goes into the message, `@` included. */
  token: string;
  /** For an assistant: who to draw. Null is Pip. */
  who?: Profile | null;
}

/** What `@` can reach from this chat. */
export interface MentionSource {
  assistants: Profile[];
  /** The assistant this chat already has, or null for Pip. */
  currentId: string | null;
  recipes: Pick<RecipeInfo, "id" | "name" | "summary" | "problem">[];
  /** Files of the chat's project. */
  projectFiles: Attachment[];
  /** Files sent earlier in this chat. Naming one points at it; it isn't sent twice. */
  chatFiles: Attachment[];
  search: (query: string) => Promise<MentionHit[]>;
  /** Reads what was picked. `used` is how many characters other mentions take. */
  read: (kind: "path" | "project" | "recipe", id: string, used: number) => Promise<Attachment>;
}

/** The heading over each kind, in the order they are shown. */
export const GROUPS: { kinds: MentionKind[]; label: string }[] = [
  { kinds: ["assistant"], label: "Assistants" },
  { kinds: ["chat"], label: "In this chat" },
  { kinds: ["project"], label: "Project files" },
  { kinds: ["file"], label: "Files" },
  { kinds: ["folder"], label: "Folders" },
  { kinds: ["recipe"], label: "Recipes" },
];

const BEFORE = /(^|[\s([{"'“‘])$/;
/** A mention ends where a word would: `@src/api.ts.` names api.ts, `@src/api.tsx` doesn't. */
const AFTER = /^(?![\p{L}\p{N}_/-]|\.[\p{L}\p{N}_])/u;

/** The `@…` the caret is in, or null. */
export function mentionQuery(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret);
  const start = before.lastIndexOf("@");
  if (start < 0 || !BEFORE.test(before.slice(0, start))) return null;
  const query = before.slice(start + 1);
  if (query.length > 80 || /\n|^\s/.test(query)) return null;
  return { start, query };
}

/** Where `token` stands in the text as a mention, or -1. */
export function findToken(text: string, token: string, anyCase = false): number {
  const [hay, needle] = anyCase ? [text.toLowerCase(), token.toLowerCase()] : [text, token];
  for (let at = hay.indexOf(needle); at >= 0; at = hay.indexOf(needle, at + 1)) {
    if (BEFORE.test(text.slice(0, at)) && AFTER.test(text.slice(at + token.length))) return at;
  }
  return -1;
}

/** Takes a mention out of the text, with the space after it. */
export function dropToken(text: string, token: string): string {
  const at = findToken(text, token);
  if (at < 0) return text;
  return text.slice(0, at) + text.slice(at + token.length).replace(/^ /, "");
}

/**
 * Who the message is for: the first assistant it names, null for Pip, or
 * undefined when it names nobody but the one who answers anyway.
 */
export function addressed(text: string, assistants: Profile[], currentId: string | null): Profile | null | undefined {
  let first: { at: number; who: Profile | null } | null = null;
  const look = (who: Profile | null) => {
    const at = findToken(text, `@${who?.name ?? "Pip"}`, true);
    if (at >= 0 && (!first || at < first.at)) first = { at, who };
  };
  assistants.forEach(look);
  if (!assistants.some((p) => p.name.toLowerCase() === "pip")) look(null);
  const found = first as { at: number; who: Profile | null } | null;
  if (!found || (found.who?.id ?? null) === currentId) return undefined;
  return found.who;
}

function matches(label: string, query: string): boolean {
  const name = label.toLowerCase();
  const q = query.toLowerCase();
  return name.startsWith(q) || name.split(/[\s/_.-]+/).some((word) => word.startsWith(q)) || (q.length > 2 && name.includes(q));
}

/** Everything the menu offers for what was typed, in the order of GROUPS. */
export function mentionItems(query: string, source: MentionSource, hits: MentionHit[], text: string, about: (p: Profile) => string): MentionItem[] {
  const some = query.length > 0;
  const out: MentionItem[] = [];
  // One assistant answers a message, so once one is named the rest are left out.
  const named = [null, ...source.assistants].some((p) => findToken(text, `@${p?.name ?? "Pip"}`, true) >= 0);
  if (!named) {
    const who: (Profile | null)[] = source.assistants.filter((p) => p.id !== source.currentId);
    if (source.currentId) who.unshift(null);
    out.push(
      ...who
        .filter((p) => matches(p?.name ?? "Pip", query))
        .slice(0, some ? 5 : 4)
        .map((p): MentionItem => ({
          kind: "assistant",
          id: p?.id ?? "",
          label: p?.name ?? "Pip",
          detail: p ? about(p) : "Answers without an assistant's instructions",
          token: `@${p?.name ?? "Pip"}`,
          who: p,
        })),
    );
  }
  const seen = new Set<string>();
  const byName = (kind: "chat" | "project", files: Attachment[], detail: string) => {
    for (const f of files) {
      if (seen.has(f.name) || !matches(f.name, query)) continue;
      seen.add(f.name);
      out.push({ kind, id: f.name, label: f.name, detail, token: `@${f.name}` });
      if ([...out].filter((o) => o.kind === kind).length >= (some ? 5 : 3)) break;
    }
  };
  byName("chat", source.chatFiles, "Already here, so it isn't sent again");
  byName("project", source.projectFiles, "From the project");
  for (const kind of ["file", "folder"] as const) {
    out.push(
      ...hits
        .filter((h) => h.kind === kind)
        .slice(0, some ? undefined : 4)
        .map((h): MentionItem => {
          const parent = h.path.replace(/\/$/, "").slice(0, -h.name.length).replace(/\/$/, "");
          return { kind, id: h.path, label: h.name, detail: parent, token: `@${h.path}` };
        }),
    );
  }
  out.push(
    ...source.recipes
      .filter((r) => !r.problem && matches(r.name, query))
      .slice(0, some ? 5 : 3)
      .map((r): MentionItem => ({ kind: "recipe", id: r.id, label: r.name, detail: r.summary, token: `@${r.name}` })),
  );
  return out;
}

/** Characters the mentioned files take, for sharing the window. */
export const usedBy = (files: Attachment[]) => files.reduce((n, f) => n + (f.mention ? f.text.length : 0), 0);

/** Leaves out files whose mention was deleted from the text. */
export function keepMentioned(text: string, files: Attachment[]): Attachment[] {
  const kept = files.filter((f) => !f.mention || findToken(text, f.mention) >= 0);
  return kept.length === files.length ? files : kept;
}

/** `@` words that could be a path typed by hand. */
function typedPaths(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/(?:^|[\s([{"'“‘])@([^\s@]+)/g)) {
    const path = m[1].replace(/[)\]}"'”’,;:!?.]+$/, "");
    if (/[/.]/.test(path) && !out.includes(path)) out.push(path);
  }
  return out;
}

type Reader = Pick<MentionSource, "read" | "recipes" | "projectFiles" | "chatFiles">;

/**
 * The files to send with a message: those attached, less the ones no longer
 * named, plus any named by hand. With `fresh`, files on disk are read again,
 * since they may have changed while the message was being written.
 */
export async function collectMentions(text: string, files: Attachment[], source: Reader, fresh = true): Promise<Attachment[]> {
  const out: Attachment[] = [];
  for (const f of keepMentioned(text, files)) {
    const again = fresh && f.mention && f.path ? await source.read("path", f.path, usedBy(out)).catch(() => f) : f;
    out.push(again);
  }
  const has = (token: string) => out.some((f) => f.mention === token || f.mention === `${token}/`);
  const add = async (kind: "path" | "project" | "recipe", id: string, token: string) => {
    if (out.length >= MAX_FILES || has(token)) return;
    // Most words after an @ aren't files. What can't be read stays plain text.
    const file = await source.read(kind, id, usedBy(out)).catch(() => null);
    if (file) out.push(file);
  };
  for (const r of source.recipes) if (!r.problem && findToken(text, `@${r.name}`) >= 0) await add("recipe", r.id, `@${r.name}`);
  for (const f of source.projectFiles) if (findToken(text, `@${f.name}`) >= 0) await add("project", f.name, `@${f.name}`);
  for (const path of typedPaths(text)) {
    if (source.chatFiles.some((f) => f.name === path)) continue;
    await add("path", path, `@${path}`);
  }
  return out;
}

/** The text cut into plain runs and mentions, for drawing. */
export function splitMentions(text: string, tokens: string[]): { text: string; mention: boolean }[] {
  const found: { at: number; end: number }[] = [];
  for (const token of new Set(tokens)) {
    let from = 0;
    for (;;) {
      const at = text.toLowerCase().indexOf(token.toLowerCase(), from);
      if (at < 0) break;
      from = at + token.length;
      if (BEFORE.test(text.slice(0, at)) && AFTER.test(text.slice(from))) found.push({ at, end: from });
    }
  }
  found.sort((a, b) => a.at - b.at || b.end - a.end);
  const out: { text: string; mention: boolean }[] = [];
  let pos = 0;
  for (const f of found) {
    if (f.at < pos) continue;
    if (f.at > pos) out.push({ text: text.slice(pos, f.at), mention: false });
    out.push({ text: text.slice(f.at, f.end), mention: true });
    pos = f.end;
  }
  if (pos < text.length) out.push({ text: text.slice(pos), mention: false });
  return out;
}
