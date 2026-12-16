import type { ProbeResult, ProbeSession, ProbeSummary } from "../api";

/**
 * The probes a quick check runs: two coding, two tool calls, then one each of
 * following instructions, reasoning, structured output and speed. Small enough
 * to finish in a few minutes on a laptop.
 */
export const QUICK_PROBES = [
  "code.add",
  "code.sign",
  "tools.weather",
  "tools.add",
  "instruct.exact",
  "reason.product",
  "struct.person",
  "speed.count",
];

const FALLBACK_CATEGORIES = ["coding", "tool_calling", "instruction_following", "reasoning", "structured_output"];

/** The quick-check probes this install has; falls back to the first of each useful category. */
export function pickQuickProbes(available: ProbeSummary[]): string[] {
  const ids = new Set(available.map((p) => p.id));
  const known = QUICK_PROBES.filter((id) => ids.has(id));
  if (known.length >= 4) return known;
  const picks: string[] = [];
  for (const category of FALLBACK_CATEGORIES) {
    picks.push(...available.filter((p) => p.category === category).slice(0, 2).map((p) => p.id));
  }
  return picks.slice(0, 8);
}

const BILLION = 1_000_000_000;

function sizeParams(size: string): number | null {
  const s = size.toLowerCase().replace(/^e/, "");
  const mix = s.match(/^(\d+)x(\d+(?:\.\d+)?)([bm])$/);
  if (mix) return Number(mix[1]) * Number(mix[2]) * (mix[3] === "b" ? BILLION : 1e6);
  const m = s.match(/^(\d+(?:\.\d+)?)([bm])$/);
  if (!m) return null;
  return Number(m[1]) * (m[2] === "b" ? BILLION : 1e6);
}

/** Q4 weights for an Ollama size tag, the same estimate the feed uses. */
export function sizeBytes(size: string): number | null {
  const n = sizeParams(size);
  return n == null ? null : (n * 4.5) / 8 * 1.05;
}

/**
 * The largest size that sits comfortably in memory (under 75% of it), so the
 * quick check runs without spilling. The smallest when none fits or memory is unknown.
 */
export function bestFitSize(sizes: string[], memoryGb: number | null): string | null {
  const known = sizes
    .map((size) => ({ size, bytes: sizeBytes(size) }))
    .filter((s): s is { size: string; bytes: number } => s.bytes != null)
    .sort((a, b) => a.bytes - b.bytes);
  if (known.length === 0) return sizes[0] ?? null;
  if (memoryGb == null) return known[0].size;
  const room = memoryGb * 1024 ** 3 * 0.75;
  const fitting = known.filter((s) => s.bytes <= room);
  return (fitting[fitting.length - 1] ?? known[0]).size;
}

export interface ModelTally {
  model: string;
  passed: number;
  total: number;
  /** Mean tokens per second over the probes that reported it. */
  tokensPerSecond: number | null;
  medianLatencyMs: number | null;
}

export interface CategoryLine {
  category: string;
  /** Passed out of run, per model, in the order of the tallies. */
  scores: { passed: number; total: number }[];
}

export interface QuickVerdict {
  tallies: ModelTally[];
  categories: CategoryLine[];
  /** One sentence for the result card. */
  headline: string;
}

function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function tally(model: string, results: ProbeResult[]): ModelTally {
  const mine = results.filter((r) => r.model === model);
  const speeds = mine.map((r) => r.tokensPerSecond).filter((v): v is number => v != null && v > 0);
  return {
    model,
    passed: mine.filter((r) => r.passed).length,
    total: mine.length,
    tokensPerSecond: speeds.length ? speeds.reduce((a, b) => a + b, 0) / speeds.length : null,
    medianLatencyMs: median(mine.map((r) => r.latencyMs)),
  };
}

/** Reads a quick-check session as "the new one against yours". The new model comes first. */
export function verdict(session: ProbeSession, newModel: string, yours: string | null, label: (key: string) => string): QuickVerdict {
  const models = yours ? [newModel, yours] : [newModel];
  const tallies = models.map((m) => tally(m, session.results));
  const categoryNames = [...new Set(session.results.map((r) => r.category))];
  const categories = categoryNames.map((category) => ({
    category,
    scores: models.map((m) => {
      const rows = session.results.filter((r) => r.model === m && r.category === category);
      return { passed: rows.filter((r) => r.passed).length, total: rows.length };
    }),
  }));
  const [a, b] = tallies;
  let headline = `${label(a.model)} passed ${a.passed} of ${a.total}.`;
  if (b) {
    let pace = "";
    if (a.tokensPerSecond != null && b.tokensPerSecond != null) {
      if (a.tokensPerSecond > b.tokensPerSecond * 1.1) pace = "faster";
      else if (a.tokensPerSecond < b.tokensPerSecond * 0.9) pace = "slower";
      else pace = "about as fast";
    }
    const speed = pace ? ` It is ${pace} than ${label(b.model)}.` : "";
    if (a.passed > b.passed) headline = `${label(a.model)} passed ${a.passed} of ${a.total}, ahead of ${label(b.model)} at ${b.passed}.${speed}`;
    else if (a.passed < b.passed) headline = `${label(b.model)} still leads, ${b.passed} to ${a.passed} of ${a.total}.${speed.replace("It is", `${label(a.model)} is`)}`;
    else headline = `A tie at ${a.passed} of ${a.total}.${speed.replace("It is", `${label(a.model)} is`)}`;
  }
  return { tallies, categories, headline };
}
