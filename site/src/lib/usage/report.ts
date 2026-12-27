import names from "./names.json";

/**
 * One day of Outrein on one Mac that chose to share. The app builds it in
 * src-tauri/src/telemetry.rs, and both sides test against example.json.
 */
export interface Report {
  install: string;
  /** In UTC, such as 2026-12-26. */
  day: string;
  app: string;
  macos: string;
  chip: string;
  memoryGb: number;
  chats: number;
  messages: number;
  tokens: number;
  toolErrors: number;
  tools: Tally;
  features: Tally;
  servers: Tally;
  models: ModelUse[];
}
export type Tally = Record<string, number>;
export interface ModelUse {
  name: string;
  steps: number;
  tokensPerSecond?: number;
}

const FORMAT = 1;
/** Bigger than any real report. */
export const MOST_BYTES = 16 * 1024;
const MOST_MODELS = 12;
const DAY_MS = 86_400_000;

const INSTALL = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const MODEL = new RegExp(`^(?:${names.families.join("|")})(?:\\d{1,2}(?:\\.\\d{1,2})?)?(?: \\d{1,3}(?:\\.\\d)?b)?$`);

export const isInstall = (value: unknown): value is string => typeof value === "string" && INSTALL.test(value);

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const count = (v: unknown, most: number): v is number => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= most;
const matching = (v: unknown, pattern: RegExp): v is string => typeof v === "string" && pattern.test(v);

/** Keeps the names this site knows. A newer app may send others, which are left out. */
function tally(value: unknown, known: string[]): Tally | null {
  if (!isRecord(value)) return null;
  const kept: Tally = {};
  for (const name of known) {
    const n = Object.hasOwn(value, name) ? value[name] : 0;
    if (!count(n, 1e6)) return null;
    if (n > 0) kept[name] = n;
  }
  return kept;
}

function modelUses(value: unknown): ModelUse[] | null {
  if (!Array.isArray(value) || value.length > MOST_MODELS) return null;
  const kept = new Map<string, ModelUse>();
  for (const m of value) {
    if (!isRecord(m) || typeof m.name !== "string" || !count(m.steps, 1e6)) return null;
    if (m.tokensPerSecond !== undefined && !count(m.tokensPerSecond, 1e5)) return null;
    const name = MODEL.test(m.name) ? m.name : "other";
    const seen = kept.get(name);
    if (seen) seen.steps += m.steps;
    else kept.set(name, { name, steps: m.steps, ...(m.tokensPerSecond === undefined ? {} : { tokensPerSecond: m.tokensPerSecond }) });
  }
  return [...kept.values()];
}

/**
 * Reads a report, or returns null. Anyone can post here, so only known fields
 * and known names come through: nothing a stranger writes can reach a page.
 */
export function readReport(body: unknown, now: Date): Report | null {
  if (!isRecord(body) || body.format !== FORMAT || !isInstall(body.install)) return null;
  if (!matching(body.day, /^\d{4}-\d{2}-\d{2}$/)) return null;
  const age = now.getTime() - Date.parse(`${body.day}T00:00:00Z`);
  // A week of catching up, and a clock that is a little fast.
  if (!(age > -DAY_MS / 24 && age < 9 * DAY_MS)) return null;
  if (!matching(body.app, /^\d{1,3}\.\d{1,3}\.\d{1,3}$/)) return null;
  if (!matching(body.macos, /^(\d{1,2}|other)$/)) return null;
  if (!matching(body.chip, /^(Apple M\d{1,2}( (Pro|Max|Ultra))?|Intel|other)$/)) return null;
  const { chats, messages, tokens, toolErrors, memoryGb } = body;
  if (!count(memoryGb, 4096) || !count(chats, 1e5) || !count(messages, 1e5) || !count(tokens, 1e9) || !count(toolErrors, 1e6)) return null;
  const tools = tally(body.tools, names.tools);
  const features = tally(body.features, names.features);
  const servers = tally(body.servers, names.servers);
  const models = modelUses(body.models);
  if (!tools || !features || !servers || !models) return null;
  return {
    install: body.install,
    day: body.day,
    app: body.app,
    macos: body.macos,
    chip: body.chip,
    memoryGb,
    chats,
    messages,
    tokens,
    toolErrors,
    tools,
    features,
    servers,
    models,
  };
}

/** Vercel's country for the connection, or ZZ when it isn't known. */
export function readCountry(header: string | null): string {
  return header && /^[A-Z]{2}$/.test(header) ? header : "ZZ";
}
