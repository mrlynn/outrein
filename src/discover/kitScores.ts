import type { ModelTests, TestedModel } from "../api";
import published from "./kitScores.json";

/** How a model did on one job kit, whoever ran it. */
export interface KitScore {
  kit: string;
  title: string;
  jobs: number;
  /** Jobs passed on every try, and on some. */
  always: number;
  sometimes: number;
  tries: number;
  /** A typical job, in seconds. */
  seconds: number;
  /** Jobs it didn't always pass, by title. */
  missed: string[];
  /** Tested on this Mac, not by us. */
  here: boolean;
  /** Tested here with older jobs or an older Outrein. */
  outdated: boolean;
}

/** One model's published run. `scripts/kit-scores.mjs` writes these. */
export interface PublishedRun {
  model: string;
  names: string[];
  quant: string;
  bytes: number;
  mac: string;
  date: string;
  kits: Record<string, Omit<KitScore, "kit" | "title" | "here" | "outdated">>;
}

export const RUNS: PublishedRun[] = published;

export const KITS: { id: string; title: string }[] = [
  { id: "engineering", title: "Engineering" },
  { id: "writing", title: "Writing and communication" },
  { id: "knowledge", title: "Knowledge work" },
  { id: "science", title: "Science and data" },
  { id: "video", title: "Video work" },
];

/**
 * A model's name without who packed it or how small: "bartowski/Qwen_Qwen3.5-9B-GGUF",
 * "engine::Qwen3.5-9B-Q4_K_M" and "ollama::qwen3.5:9b" are all "qwen3.5-9b".
 */
export function plainName(name: string): string {
  return name
    .replace(/^(hf:|.*::)/, "")
    .replace(/^.*\//, "")
    .toLowerCase()
    .replace(/:latest$/, "")
    .replace(":", "-")
    .replace(/^(qwen|meta|meta-llama)_/, "")
    .replace(/[-.]gguf$/, "")
    .replace(/[-.](ud-)?i?q\d+(_[a-z0-9]+)*$/, "");
}

/** Our run of these weights, if we did one. A finetune or an uncensored copy is another model, so names must match in full. */
export function publishedFor(name: string): PublishedRun | null {
  const plain = plainName(name);
  return RUNS.find((run) => run.names.some((n) => plainName(n) === plain)) ?? null;
}

/** Jobs passed on every try, over all kits. */
export function totals(run: PublishedRun): { always: number; jobs: number } {
  return Object.values(run.kits).reduce((sum, k) => ({ always: sum.always + k.always, jobs: sum.jobs + k.jobs }), { always: 0, jobs: 0 });
}

const fromHere = (t: TestedModel, title: string): KitScore => ({
  kit: t.kit,
  title,
  jobs: t.jobs,
  always: t.always,
  sometimes: t.sometimes,
  tries: t.rounds,
  seconds: t.medianSeconds,
  missed: t.missed,
  here: true,
  outdated: t.outdated,
});

/** One score a kit, or null where there is none. A finished test on this Mac says more than ours, unless it is out of date. */
export function scoresFor(run: PublishedRun | null, tests: ModelTests | null, localKey: string | null): { id: string; title: string; score: KitScore | null }[] {
  return KITS.map(({ id, title }) => {
    const mine = localKey ? tests?.tested.find((t) => t.model === localKey && t.kit === id && t.finished) : undefined;
    const ours = run?.kits[id];
    const score =
      mine && (!mine.outdated || !ours) ? fromHere(mine, title) : ours ? { ...ours, kit: id, title, here: false, outdated: false } : null;
    return { id, title, score };
  });
}
