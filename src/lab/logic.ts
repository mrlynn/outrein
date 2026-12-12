/**
 * Scorecard math for the harness lab. This matches `lab.rs`:
 * the mean is the arithmetic mean, and the spread is the sample standard
 * deviation (divide by n − 1). A difference is within noise when the
 * mean ± spread ranges overlap. Fewer than two values on either side is
 * always within noise (`too_few`). An empty side is `no_data`.
 */

import type { LabDial, LabVariant } from "../api";

export type Dial = LabDial;

export const DIAL_ORDER: Dial[] = [
  "systemPrompt",
  "toolMode",
  "schemaVerbosity",
  "temperature",
  "topP",
  "topK",
  "seed",
  "numPredict",
  "numCtx",
  "think",
  "planFirst",
  "delegate",
  "skill",
];

export interface DialCopy {
  id: Dial;
  label: string;
  short: string;
  about: string;
  expect: string;
}

export const DIALS: DialCopy[] = [
  {
    id: "systemPrompt",
    label: "System prompt",
    short: "prompt",
    about: "The system prompt is the instruction the harness places in front of every probe. A profile is a saved prompt you can drop in here.",
    expect: "Changing the instruction usually moves the answers more than swapping the model. A longer prompt also costs more prompt tokens.",
  },
  {
    id: "toolMode",
    label: "Tool mode",
    short: "tools",
    about: "Native mode sends a tools array and reads a structured call. Prompt mode writes the tools into the system prompt and reads <tool_call> blocks out of the reply.",
    expect: "Prompt mode adds tokens, and the repair rate can rise, because the harness has to parse the reply instead of receiving a call.",
  },
  {
    id: "schemaVerbosity",
    label: "Tool-schema verbosity",
    short: "schema",
    about: "Full sends each tool’s description. Minimal keeps the name, the types, and which fields are required, and drops the prose.",
    expect: "The pass rate may dip when the model has less to go on. The prompt-token row is where the cost of the verbose schema shows up.",
  },
  {
    id: "temperature",
    label: "Temperature",
    short: "temperature",
    about: "Temperature scales how sharply the model prefers likely next tokens. Zero is the most repeatable. Higher lets in less likely words.",
    expect: "Pass rate and the spread usually grow together as temperature rises. Latency barely moves.",
  },
  {
    id: "topP",
    label: "top_p",
    short: "top_p",
    about: "top_p keeps the smallest set of next tokens whose probabilities add up to p, and samples only from those.",
    expect: "A lower top_p makes replies more conservative. Leave it empty to use the model server’s default.",
  },
  {
    id: "topK",
    label: "top_k",
    short: "top_k",
    about: "top_k keeps only the k most likely next tokens. A small k is stricter than a large one.",
    expect: "Very small values can make the model repetitive. Leave it empty to use the model server’s default.",
  },
  {
    id: "seed",
    label: "Seed",
    short: "seed",
    about: "The seed starts the random sampler. The same seed and the same prompt tend to produce the same reply.",
    expect: "When seed is the dial, each side keeps the seed you set, on every repetition. Otherwise each repetition gets its own seed and both sides share it.",
  },
  {
    id: "numPredict",
    label: "num_predict",
    short: "num_predict",
    about: "num_predict is the cap on how many tokens the reply may contain. The server stops when it reaches the cap.",
    expect: "A tight cap can cut an answer off, which shows up as a failed probe and a shorter reply. Leave it empty to use the probe’s usual cap.",
  },
  {
    id: "numCtx",
    label: "Context size",
    short: "context",
    about: "Context size (num_ctx) is the window, in tokens, the server is told it may use. The prompt and the reply share that window.",
    expect: "A window that is too small drops the start of a long probe. A larger window uses more memory and can start more slowly.",
  },
  {
    id: "think",
    label: "Thinking",
    short: "thinking",
    about: "Thinking asks the server to reason before it answers, where the model supports it. The reasoning is not part of the scored reply.",
    expect: "Turns often take longer. Models that ignore the flag will look the same on both sides.",
  },
  {
    id: "planFirst",
    label: "Plan first",
    short: "plan first",
    about: "Plan first asks the model for a numbered plan before it acts, approves that plan as written, and then runs the probe. It is the Lab version of plan mode in chat.",
    expect: "Each trial makes two model calls, so latency and prompt tokens rise. Watch whether the pass rate rises enough to pay for them.",
  },
  {
    id: "delegate",
    label: "Subagent",
    short: "subagent",
    about: "Single agent runs the probe directly. Delegating makes the model hand the probe to a subagent with the delegate tool. The subagent starts with a clean context: the probe’s system prompt and tools, and only the brief it was given. If it calls a tool, that call is scored. Otherwise its report goes back to the main model, whose answer is scored.",
    expect: "Each trial makes two or three model calls, but each call sees less. Watch the pass rate: a model that writes a weak brief loses details the subagent needed. Pair it with a small context size to see what isolation buys a small-window model.",
  },
  {
    id: "skill",
    label: "Skill",
    short: "skill",
    about: "A skill is a folder of instructions from your skills library. With the dial on, the skill’s instructions join the system prompt for every probe. It asks whether that skill helps this model, before you rely on it in chat. The experiment keeps the text it ran with, so a re-run uses the same instructions.",
    expect: "Prompt tokens rise by the length of the skill. A skill written for a large model can confuse a small one, so the pass rate can fall as well as rise.",
  },
];

export const ONE_DIAL_NOTE =
  "Only one dial can change, so a difference in the scorecard can be attributed to that dial. Everything else is held constant.";

export const CONFOUND_NOTE =
  "Confounded override. A and B may differ in more than one dial. The scorecard will say the result cannot be attributed to a single change.";

export const CONFOUND_BANNER =
  "Confounded. A and B differ in more than one dial, so this result cannot be attributed to a single change.";

export const SEED_NOTE =
  "Each repetition uses a different seed, and A and B share that seed, so a wobble in sampling is not mistaken for the dial. When the dial is the seed, the seed stays on the value you set.";

export const NOISE_NOTE =
  "Spread is the sample standard deviation, how far the repetitions sit from the mean. A difference is within noise when the mean ± spread ranges overlap. Fewer than two repetitions is always within noise, because one run has no spread.";

export function dialCopy(dial: Dial): DialCopy {
  switch (dial) {
    case "systemPrompt":
    case "toolMode":
    case "schemaVerbosity":
    case "temperature":
    case "topP":
    case "topK":
    case "seed":
    case "numPredict":
    case "numCtx":
    case "think":
    case "planFirst":
    case "delegate":
    case "skill": {
      const found = DIALS.find((item) => item.id === dial);
      if (found) return found;
      throw new Error(dial);
    }
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
}

export function defaultVariant(): LabVariant {
  return {
    systemPrompt: "",
    toolMode: "native",
    schemaVerbosity: "full",
    temperature: 0,
    topP: null,
    topK: null,
    seed: null,
    numPredict: null,
    numCtx: 4096,
    think: false,
    planFirst: false,
    delegate: false,
    skill: "",
  };
}

function floatEq(a: number, b: number): boolean {
  return Math.abs(a - b) < 1e-4;
}

function optFloatEq(a: number | null, b: number | null): boolean {
  if (a == null && b == null) return true;
  if (a == null || b == null) return false;
  return floatEq(a, b);
}

export function sameDial(dial: Dial, a: LabVariant, b: LabVariant): boolean {
  switch (dial) {
    case "systemPrompt":
      return a.systemPrompt === b.systemPrompt;
    case "toolMode":
      return a.toolMode === b.toolMode;
    case "schemaVerbosity":
      return a.schemaVerbosity === b.schemaVerbosity;
    case "temperature":
      return floatEq(a.temperature, b.temperature);
    case "topP":
      return optFloatEq(a.topP, b.topP);
    case "topK":
      return a.topK === b.topK;
    case "seed":
      return a.seed === b.seed;
    case "numPredict":
      return a.numPredict === b.numPredict;
    case "numCtx":
      return a.numCtx === b.numCtx;
    case "think":
      return a.think === b.think;
    case "planFirst":
      return !!a.planFirst === !!b.planFirst;
    case "delegate":
      return !!a.delegate === !!b.delegate;
    case "skill":
      return (a.skill ?? "") === (b.skill ?? "");
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
}

export function differingDials(a: LabVariant, b: LabVariant): Dial[] {
  return DIAL_ORDER.filter((dial) => !sameDial(dial, a, b));
}

/** B’s value for every dial except `dial` is replaced with A’s, so the pair differs in one place. */
export function collapseToDial(base: LabVariant, other: LabVariant, dial: Dial): LabVariant {
  const next = { ...base };
  switch (dial) {
    case "systemPrompt":
      next.systemPrompt = other.systemPrompt;
      break;
    case "toolMode":
      next.toolMode = other.toolMode;
      break;
    case "schemaVerbosity":
      next.schemaVerbosity = other.schemaVerbosity;
      break;
    case "temperature":
      next.temperature = other.temperature;
      break;
    case "topP":
      next.topP = other.topP;
      break;
    case "topK":
      next.topK = other.topK;
      break;
    case "seed":
      next.seed = other.seed;
      break;
    case "numPredict":
      next.numPredict = other.numPredict;
      break;
    case "numCtx":
      next.numCtx = other.numCtx;
      break;
    case "think":
      next.think = other.think;
      break;
    case "planFirst":
      next.planFirst = !!other.planFirst;
      break;
    case "delegate":
      next.delegate = !!other.delegate;
      break;
    case "skill":
      next.skill = other.skill ?? "";
      next.skillText = other.skillText;
      break;
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
  if (sameDial(dial, base, next)) return diverge(base, dial);
  return next;
}

/** Library skills the skill dial can pick from. LabView fills this in. */
let knownSkills: string[] = [];

export function setKnownSkills(names: string[]): void {
  knownSkills = [...names];
}

export function getKnownSkills(): string[] {
  return knownSkills;
}

/** A second variant that differs from `base` in exactly `dial`. */
export function diverge(base: LabVariant, dial: Dial, skills: string[] = knownSkills): LabVariant {
  const next = { ...base };
  switch (dial) {
    case "systemPrompt":
      next.systemPrompt = base.systemPrompt.trim() ? "" : "Answer in one short sentence.";
      break;
    case "toolMode":
      next.toolMode = base.toolMode === "native" ? "prompt" : "native";
      break;
    case "schemaVerbosity":
      next.schemaVerbosity = base.schemaVerbosity === "full" ? "minimal" : "full";
      break;
    case "temperature":
      next.temperature = Math.abs(base.temperature) < 1e-4 ? 0.8 : 0;
      break;
    case "topP":
      next.topP = base.topP == null ? 0.9 : null;
      break;
    case "topK":
      next.topK = base.topK == null ? 40 : null;
      break;
    case "seed":
      next.seed = base.seed == null ? 7 : null;
      break;
    case "numPredict":
      next.numPredict = base.numPredict == null ? 128 : null;
      break;
    case "numCtx":
      next.numCtx = base.numCtx === 4096 ? 8192 : 4096;
      break;
    case "think":
      next.think = base.think === false ? true : false;
      break;
    case "planFirst":
      next.planFirst = !base.planFirst;
      if (next.planFirst) next.delegate = false;
      break;
    case "delegate":
      next.delegate = !base.delegate;
      if (next.delegate) next.planFirst = false;
      break;
    case "skill":
      next.skill = base.skill ? "" : (skills[0] ?? "");
      next.skillText = undefined;
      break;
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
  return next;
}

export function dialValue(dial: Dial, variant: LabVariant): string {
  switch (dial) {
    case "systemPrompt":
      return variant.systemPrompt.trim() ? "custom" : "probe’s prompt";
    case "toolMode":
      return variant.toolMode === "native" ? "native" : "prompt";
    case "schemaVerbosity":
      return variant.schemaVerbosity === "full" ? "full" : "minimal";
    case "temperature":
      return String(variant.temperature);
    case "topP":
      return variant.topP == null ? "default" : String(variant.topP);
    case "topK":
      return variant.topK == null ? "default" : String(variant.topK);
    case "seed":
      return variant.seed == null ? "default" : String(variant.seed);
    case "numPredict":
      return variant.numPredict == null ? "default" : String(variant.numPredict);
    case "numCtx":
      return variant.numCtx.toLocaleString();
    case "think":
      if (variant.think == null) return "default";
      return variant.think ? "on" : "off";
    case "planFirst":
      return variant.planFirst ? "on" : "off";
    case "delegate":
      return variant.delegate ? "delegating" : "single";
    case "skill":
      return variant.skill ? variant.skill : "none";
    default: {
      const unexpected: never = dial;
      return unexpected;
    }
  }
}

export function heldConstant(variant: LabVariant, dial: Dial): string {
  return DIALS.filter((item) => item.id !== dial)
    .map((item) => `${item.short} ${dialValue(item.id, variant)}`)
    .join(" · ");
}

export interface Spread {
  mean: number;
  spread: number | null;
  n: number;
}

export type NoiseKind = "no_data" | "too_few" | "overlap" | "clear";

export function summarize(values: number[]): Spread {
  const n = values.length;
  if (n === 0) return { mean: 0, spread: null, n: 0 };
  const mean = values.reduce((sum, value) => sum + value, 0) / n;
  if (n < 2) return { mean, spread: null, n };
  const variance = values.reduce((sum, value) => {
    const d = value - mean;
    return sum + d * d;
  }, 0) / (n - 1);
  return { mean, spread: Math.sqrt(variance), n };
}

export function withinNoise(a: number[], b: number[]): { within: boolean; noise: NoiseKind } {
  if (a.length === 0 || b.length === 0) return { within: true, noise: "no_data" };
  if (a.length < 2 || b.length < 2) return { within: true, noise: "too_few" };
  const left = summarize(a);
  const right = summarize(b);
  const leftSpread = left.spread ?? 0;
  const rightSpread = right.spread ?? 0;
  const overlap = left.mean - leftSpread <= right.mean + rightSpread && right.mean - rightSpread <= left.mean + leftSpread;
  return overlap ? { within: true, noise: "overlap" } : { within: false, noise: "clear" };
}

export function noisePhrase(noise: NoiseKind, delta: number | null): string {
  switch (noise) {
    case "no_data":
      return "No data";
    case "too_few":
      return "Too few repetitions";
    case "overlap":
      if (delta != null && Math.abs(delta) < 1e-9) return "No difference";
      return "Within noise";
    case "clear":
      if (delta != null && Math.abs(delta) < 1e-9) return "No difference";
      return "Clear of the noise";
    default: {
      const unexpected: never = noise;
      return unexpected;
    }
  }
}

export interface TrialSample {
  variant: string;
  probeId: string;
  title: string;
  category: string;
  passed: boolean;
  repairRate: number | null;
  tokensPerSecond: number | null;
  latencyMs: number;
  promptTokens: number | null;
  steps: number;
}

export interface MetricCell {
  meanA: number | null;
  spreadA: number | null;
  nA: number;
  meanB: number | null;
  spreadB: number | null;
  nB: number;
  delta: number | null;
  withinNoise: boolean;
  noise: NoiseKind;
}

export interface ScoreRow {
  id: string;
  title: string;
  kind: "probe" | "category" | "overall";
  category: string | null;
  passRate: MetricCell;
  repairRate: MetricCell;
  tokensPerSecond: MetricCell;
  latencyMs: MetricCell;
  promptTokens: MetricCell;
  steps: MetricCell;
}

export type MetricKey = "passRate" | "repairRate" | "tokensPerSecond" | "latencyMs" | "promptTokens" | "steps";

export const METRICS: { key: MetricKey; label: string }[] = [
  { key: "passRate", label: "Pass rate" },
  { key: "repairRate", label: "Repair rate" },
  { key: "tokensPerSecond", label: "Tokens per second" },
  { key: "latencyMs", label: "Latency" },
  { key: "promptTokens", label: "Prompt tokens" },
  { key: "steps", label: "Steps" },
];

function categoryLabel(category: string): string {
  switch (category) {
    case "tool_calling":
      return "Tool calling";
    case "instruction_following":
      return "Instruction following";
    case "reasoning":
      return "Reasoning";
    case "coding":
      return "Coding";
    case "long_context":
      return "Long context";
    case "structured_output":
      return "Structured output";
    case "latency":
      return "Latency";
    case "tokens_per_sec":
      return "Tokens per second";
    default:
      return category.split("_").join(" ");
  }
}

export function scorecard(trials: TrialSample[], probeOrder: string[]): ScoreRow[] {
  const rows: ScoreRow[] = [];
  const seen: string[] = [];
  for (const id of probeOrder) {
    if (trials.some((trial) => trial.probeId === id) && !seen.includes(id)) seen.push(id);
  }
  for (const trial of trials) {
    if (!seen.includes(trial.probeId)) seen.push(trial.probeId);
  }
  for (const id of seen) {
    const sample = trials.find((trial) => trial.probeId === id);
    rows.push(rowFor(id, sample?.title ?? id, "probe", sample?.category ?? null, trials, (trial) => trial.probeId === id));
  }
  const categories: string[] = [];
  for (const trial of trials) {
    if (!categories.includes(trial.category)) categories.push(trial.category);
  }
  for (const category of categories) {
    rows.push(
      rowFor(`category:${category}`, categoryLabel(category), "category", category, trials, (trial) => trial.category === category),
    );
  }
  if (trials.length > 0) {
    rows.push(rowFor("overall", "Overall", "overall", null, trials, () => true));
  }
  return rows;
}

function rowFor(
  id: string,
  title: string,
  kind: ScoreRow["kind"],
  category: string | null,
  trials: TrialSample[],
  keep: (trial: TrialSample) => boolean,
): ScoreRow {
  const picked = trials.filter(keep);
  return {
    id,
    title,
    kind,
    category,
    passRate: metric(picked, (trial) => (trial.passed ? 1 : 0)),
    repairRate: metric(picked, (trial) => trial.repairRate),
    tokensPerSecond: metric(picked, (trial) => trial.tokensPerSecond),
    latencyMs: metric(picked, (trial) => trial.latencyMs),
    promptTokens: metric(picked, (trial) => trial.promptTokens),
    steps: metric(picked, (trial) => trial.steps),
  };
}

function metric(trials: TrialSample[], value: (trial: TrialSample) => number | null): MetricCell {
  const a = side(trials, "a", value);
  const b = side(trials, "b", value);
  const noise = withinNoise(a, b);
  const left = summarize(a);
  const right = summarize(b);
  return {
    meanA: left.n > 0 ? left.mean : null,
    spreadA: left.spread,
    nA: left.n,
    meanB: right.n > 0 ? right.mean : null,
    spreadB: right.spread,
    nB: right.n,
    delta: left.n > 0 && right.n > 0 ? right.mean - left.mean : null,
    withinNoise: noise.within,
    noise: noise.noise,
  };
}

function side(trials: TrialSample[], variant: string, value: (trial: TrialSample) => number | null): number[] {
  const out: number[] = [];
  for (const trial of trials) {
    if (trial.variant !== variant) continue;
    const next = value(trial);
    if (next != null) out.push(next);
  }
  return out;
}

export function formatMean(key: MetricKey, value: number | null, spread: number | null): string {
  if (value == null) return "—";
  const body = formatValue(key, value);
  if (spread == null) return body;
  return `${body} ± ${formatSpread(key, spread)}`;
}

export function formatDelta(key: MetricKey, delta: number | null): string {
  if (delta == null) return "—";
  const sign = delta > 0 ? "+" : delta < 0 ? "−" : "";
  const abs = Math.abs(delta);
  switch (key) {
    case "passRate":
    case "repairRate":
      return `${sign}${Math.round(abs * 100)} pts`;
    case "latencyMs":
      return `${sign}${Math.round(abs)} ms`;
    case "tokensPerSecond":
      return `${sign}${abs.toFixed(1)} tok/s`;
    case "promptTokens":
      return `${sign}${Math.round(abs)}`;
    case "steps":
      return `${sign}${Number.isInteger(abs) ? abs.toFixed(0) : abs.toFixed(1)}`;
    default: {
      const unexpected: never = key;
      return unexpected;
    }
  }
}

function formatValue(key: MetricKey, value: number): string {
  switch (key) {
    case "passRate":
    case "repairRate":
      return `${Math.round(value * 100)}%`;
    case "latencyMs":
      return `${Math.round(value)} ms`;
    case "tokensPerSecond":
      return `${value.toFixed(1)} tok/s`;
    case "promptTokens":
      return Math.round(value).toLocaleString();
    case "steps":
      return Number.isInteger(value) ? value.toFixed(0) : value.toFixed(1);
    default: {
      const unexpected: never = key;
      return unexpected;
    }
  }
}

function formatSpread(key: MetricKey, spread: number): string {
  switch (key) {
    case "passRate":
    case "repairRate":
      return `${Math.round(spread * 100)} pts`;
    case "latencyMs":
      return `${Math.round(spread)} ms`;
    case "tokensPerSecond":
      return `${spread.toFixed(1)}`;
    case "promptTokens":
      return Math.round(spread).toLocaleString();
    case "steps":
      return spread.toFixed(1);
    default: {
      const unexpected: never = key;
      return unexpected;
    }
  }
}

export interface RequestSnapshot {
  messages: { role: string; content: string }[];
  tools?: unknown[] | null;
  options: {
    numCtx: number;
    temperature?: number | null;
    topP?: number | null;
    topK?: number | null;
    seed?: number | null;
    numPredict?: number | null;
    think?: boolean | null;
    keepAlive?: string | null;
    maxTokens?: number | null;
  };
}

export function requestChanges(a: RequestSnapshot, b: RequestSnapshot): string[] {
  const changes: string[] = [];
  const options: { key: keyof RequestSnapshot["options"]; label: string }[] = [
    { key: "numCtx", label: "num_ctx" },
    { key: "temperature", label: "temperature" },
    { key: "topP", label: "top_p" },
    { key: "topK", label: "top_k" },
    { key: "seed", label: "seed" },
    { key: "numPredict", label: "num_predict" },
    { key: "think", label: "thinking" },
    { key: "keepAlive", label: "keep_alive" },
    { key: "maxTokens", label: "max_tokens" },
  ];
  for (const option of options) {
    const left = shownOption(a.options[option.key]);
    const right = shownOption(b.options[option.key]);
    if (left !== right) changes.push(`${option.label} ${left} → ${right}`);
  }
  if (JSON.stringify(a.messages) !== JSON.stringify(b.messages)) changes.push("The messages differ.");
  if (JSON.stringify(a.tools ?? null) !== JSON.stringify(b.tools ?? null)) changes.push("The tool schemas differ.");
  return changes;
}

function shownOption(value: unknown): string {
  if (value == null || value === "") return "default";
  if (value === true) return "on";
  if (value === false) return "off";
  return String(value);
}
