import type { Conversation, Profile } from "../api";

/** How many birds stand on the composer beside the one you're talking to. */
export const PERCH_MAX = 4;

/** Whether an assistant may call a tool, as `Profile::allows` decides it in the core. */
export function allows(p: Pick<Profile, "allowedTools">, tool: string): boolean {
  if (p.allowedTools === null) return true;
  return p.allowedTools.some((a) => (a.endsWith("*") ? tool.startsWith(a.slice(0, -1)) : a === tool));
}

const ABILITIES: { tools: string[]; can: string; off: string }[] = [
  { tools: ["read_file"], can: "read files", off: "reading files" },
  { tools: ["write_file", "search_replace"], can: "change files", off: "changing files" },
  { tools: ["web_search", "fetch_url"], can: "go online", off: "going online" },
  { tools: ["run_shell"], can: "run commands", off: "running commands" },
];

function join(words: string[]): string {
  return words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`;
}

/** What an assistant can and can't do, in a sentence or two. */
export function limitsLine(p: Profile, useTools: boolean): string {
  if (!useTools) return `Tools are off, so ${p.name} can only talk.`;
  const has = (a: (typeof ABILITIES)[number]) => a.tools.some((t) => allows(p, t));
  const on = ABILITIES.filter(has).map((a) => a.can);
  const off = ABILITIES.filter((a) => !has(a)).map((a) => a.off);
  const can = on.length ? `${p.name} can ${join(on)}.` : `${p.name} can't touch files, go online or run commands.`;
  if (!on.length || !off.length) return can;
  const rest = join(off);
  return `${can} ${rest[0].toUpperCase()}${rest.slice(1)} ${off.length > 1 ? "are" : "is"} off.`;
}

/** Assistants with the ones you talked to last first, then by name. */
export function byLastUse(profiles: Profile[], conversations: Conversation[]): Profile[] {
  const last = new Map<string, string>();
  for (const c of conversations) {
    if (c.profileId && c.updatedAt > (last.get(c.profileId) ?? "")) last.set(c.profileId, c.updatedAt);
  }
  return [...profiles].sort(
    (a, b) => (last.get(b.id) ?? "").localeCompare(last.get(a.id) ?? "") || a.name.localeCompare(b.name),
  );
}

/** Who stands beside the one you're talking to. Null is Pip, who is always there when you've picked someone else. */
export function perch(ordered: Profile[], currentId: string | null): (Profile | null)[] {
  const others = ordered.filter((p) => p.id !== currentId);
  return (currentId ? [null, ...others] : others).slice(0, PERCH_MAX);
}

/** The chat's model and tools switch. */
export interface Setup {
  model: string;
  useTools: boolean;
}

/** What picking an assistant changed, so going back to Pip can undo it. */
export interface Borrowed {
  base: Setup;
  applied: Setup;
}

/**
 * The model and tools to use after picking `next` (null for Pip). An assistant
 * without a model of its own, and Pip, go back to what you had before, unless
 * you have changed it yourself since.
 */
export function switchSetup(
  now: Setup,
  borrowed: Borrowed | null,
  next: Pick<Profile, "model" | "useTools"> | null,
  available: (model: string) => boolean,
): { setup: Setup; borrowed: Borrowed | null } {
  const base: Setup = borrowed
    ? {
        model: now.model === borrowed.applied.model ? borrowed.base.model : now.model,
        useTools: now.useTools === borrowed.applied.useTools ? borrowed.base.useTools : now.useTools,
      }
    : now;
  if (!next) return { setup: base, borrowed: null };
  const setup = { model: next.model && available(next.model) ? next.model : base.model, useTools: next.useTools };
  return { setup, borrowed: { base, applied: setup } };
}
