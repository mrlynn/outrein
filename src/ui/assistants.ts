import type { Conversation, Profile, ToolSetting } from "../api";

/** How many birds stand on the composer beside the one you're talking to. */
export const PERCH_MAX = 4;

/** Whether an assistant may call a tool, as `Profile::allows` decides it in the core. */
export function allows(p: Pick<Profile, "allowedTools">, tool: string): boolean {
  if (p.allowedTools === null) return true;
  return p.allowedTools.some((a) => (a.endsWith("*") ? tool.startsWith(a.slice(0, -1)) : a === tool));
}

export interface Ability {
  id: "read" | "change" | "online" | "commands";
  label: string;
  /** Having any of these is having the ability. */
  tools: string[];
  /** Tools that come and go with it. */
  also: string[];
  can: string;
  off: string;
}

/** What an assistant may do, as a person would put it. */
export const ABILITIES: Ability[] = [
  {
    id: "read",
    label: "Read files",
    tools: ["read_file"],
    also: ["list_dir", "glob", "grep", "search_code", "library_search", "library_read", "wiki_search", "wiki_read", "load_skill", "git_status", "git_diff", "git_log"],
    can: "read files",
    off: "reading files",
  },
  {
    id: "change",
    label: "Change files",
    tools: ["write_file", "search_replace"],
    also: ["git_commit", "wiki_write", "library_copy", "transform_image", "image_generate", "image_edit"],
    can: "change files",
    off: "changing files",
  },
  { id: "online", label: "Go online", tools: ["web_search", "fetch_url"], also: [], can: "go online", off: "going online" },
  { id: "commands", label: "Run commands", tools: ["run_shell"], also: ["git_push", "open_pull_request"], can: "run commands", off: "running commands" },
];

const has = (p: Pick<Profile, "allowedTools">, a: Ability) => a.tools.some((t) => allows(p, t));

/** Whether an assistant has an ability, with its tools switch taken into account. */
export const isAble = (p: Pick<Profile, "allowedTools" | "useTools">, a: Ability) => p.useTools && has(p, a);

/**
 * Turns one ability on or off and leaves the rest alone. `known` is every tool
 * there is, for when an assistant that may use them all loses some.
 */
export function setAble(p: Profile, a: Ability, on: boolean, known: string[]): Profile {
  const group = [...a.tools, ...a.also];
  if (on) {
    if (p.useTools && p.allowedTools === null) return p;
    const now = p.useTools ? (p.allowedTools ?? []) : [];
    // An edit it can now make is shown first, unless you say otherwise.
    return { ...p, useTools: true, allowedTools: [...new Set([...now, ...group])], reviewEdits: a.id === "change" ? true : p.reviewEdits };
  }
  const now = p.allowedTools ?? [...new Set([...ABILITIES.flatMap((x) => [...x.tools, ...x.also]), ...known])];
  return { ...p, allowedTools: now.filter((t) => !group.includes(t)) };
}

/** What an assistant needs to keep files in its own library. */
export const KEEP_TOOL = "library_save";

/** The voices offered, in the order shown. */
export const TONES = ["warm", "plain", "brief", "calm", "exact", "curious", "playful", "blunt"];

/** What an assistant is for, in a line: its own, or the start of its job. */
export function aboutLine(p: Pick<Profile, "tagline" | "systemPrompt">): string {
  if (p.tagline) return p.tagline;
  const line = p.systemPrompt.trim().split("\n")[0];
  const end = line.search(/[.!?](\s|$)/);
  return end < 0 ? line : line.slice(0, end);
}

/** A blank assistant. It can read files and nothing else until you say so. */
export const blankAssistant = (): Profile => ({
  id: "",
  name: "",
  icon: null,
  tagline: null,
  look: "reader",
  greeting: null,
  tone: [],
  sample: null,
  kit: null,
  systemPrompt: "",
  model: null,
  fastModel: null,
  heavyModel: null,
  verifyCommand: null,
  verifyMaxRetries: 2,
  reviewEdits: false,
  planFirst: false,
  useTools: true,
  allowedTools: [...ABILITIES[0].tools, ...ABILITIES[0].also, KEEP_TOOL],
});

function join(words: string[]): string {
  return words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`;
}

/** What an assistant can and can't do, in a sentence or two. */
export function limitsLine(p: Profile, useTools: boolean): string {
  if (!useTools) return `Tools are off, so ${p.name} can only talk.`;
  const on = ABILITIES.filter((a) => has(p, a)).map((a) => a.can);
  const off = ABILITIES.filter((a) => !has(p, a)).map((a) => a.off);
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
  /** Pip picks the model. */
  auto: boolean;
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
 * you have changed it yourself since. An assistant with a model of its own
 * runs on it, so Auto rests until you go back.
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
        auto: now.auto === borrowed.applied.auto && (now.auto || now.model === borrowed.applied.model) ? borrowed.base.auto : now.auto,
        useTools: now.useTools === borrowed.applied.useTools ? borrowed.base.useTools : now.useTools,
      }
    : now;
  if (!next) return { setup: base, borrowed: null };
  const own = next.model && available(next.model) ? next.model : null;
  const setup = { model: own ?? base.model, auto: !own && base.auto, useTools: next.useTools };
  return { setup, borrowed: { base, applied: setup } };
}

/** An app, plugin or MCP server, and the tools it brings. */
export interface ToolGroup {
  name: string;
  /** Allows every tool it has, also ones it gets later. Without one, its tools are named. */
  pattern?: string;
  tools: { name: string; label: string; about: string }[];
}

const MAC_APPS: [string, string][] = [
  ["Calendar", "calendar_"],
  ["Reminders", "reminders_"],
  ["Contacts", "contacts_"],
];

function plainly(tool: string): string {
  const words = tool.replace(/[-_]+/g, " ").trim();
  return words ? words[0].toUpperCase() + words.slice(1) : tool;
}

/** What an assistant can be given beside the built-in tools. `macApps` are the connected ones, by name. */
export function toolGroups(tools: ToolSetting[], macApps: string[]): ToolGroup[] {
  const entry = (t: ToolSetting, prefix: string) => ({ name: t.name, label: plainly(t.name.startsWith(prefix) ? t.name.slice(prefix.length) : t.name), about: t.description });
  const mac = MAC_APPS.filter(([name]) => macApps.includes(name)).map(([name, prefix]) => ({
    name,
    tools: tools.filter((t) => t.source === "Built-in" && t.name.startsWith(prefix)).map((t) => entry(t, prefix)),
  }));
  const outside = [...new Set(tools.filter((t) => t.source !== "Built-in").map((t) => t.source))].map((name) => {
    const prefix = `${name.replace(/[^A-Za-z0-9_-]/g, "_")}__`;
    return { name, pattern: `${prefix}*`, tools: tools.filter((t) => t.source === name).map((t) => entry(t, prefix)) };
  });
  return [...mac, ...outside].filter((g) => g.tools.length);
}

/** How many of a group's tools an assistant may use. */
export const usedOf = (p: Pick<Profile, "allowedTools" | "useTools">, g: ToolGroup) => (p.useTools ? g.tools.filter((t) => allows(p, t.name)).length : 0);

/** Gives an assistant exactly these tools of a group, and leaves the rest alone. `known` is every tool there is. */
export function setGroup(p: Profile, g: ToolGroup, chosen: string[], known: string[]): Profile {
  const everything = chosen.length === g.tools.length;
  if (everything && p.useTools && p.allowedTools === null) return p;
  const now = p.useTools ? (p.allowedTools ?? known) : [];
  const names = g.tools.map((t) => t.name);
  const rest = now.filter((t) => t !== g.pattern && !names.includes(t));
  return { ...p, useTools: p.useTools || chosen.length > 0, allowedTools: [...rest, ...(everything && g.pattern ? [g.pattern] : chosen)] };
}
