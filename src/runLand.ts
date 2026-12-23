import type { TraceStep } from "./api";
import { formatMsShort, stepWindow, visibleSteps, type Lane } from "./runLanes";

/** The shape of a run drawn as land: time across, context window use up. No pixels and no React in here. */

/** Who was busy at a moment. "you" is a wait for the person. */
export type Busy = "you" | "subagent" | "tool" | "model" | "verify";

export interface Span {
  busy: Busy;
  start: number;
  end: number;
}

/** Share of the context window in use (0 to 1) at a time. */
export interface Knot {
  at: number;
  level: number;
}

export interface Mark {
  /** Position among the visible steps. */
  cursor: number;
  at: number;
  label: string;
  tone: Lane | "you";
  /** 0 is kept first when labels don't all fit. */
  rank: number;
  /** The trail doubles back here: a repair or a stop. */
  curl: boolean;
}

export interface Branch {
  cursor: number;
  name: string;
  start: number;
  end: number;
  knots: Knot[];
  row: number;
}

export interface Land {
  start: number;
  end: number;
  spans: Span[];
  knots: Knot[];
  marks: Mark[];
  branches: Branch[];
}

const MAX_ROWS = 3;

function tokens(step: TraceStep): { prompt: number; reply: number; window: number } | null {
  const window = step.context?.numCtx ?? step.request?.options.numCtx ?? 0;
  const fill = step.context;
  const prompt = fill?.promptEvalCount ?? step.response?.promptEvalCount ?? (fill ? fill.system + fill.tools + fill.history : null);
  if (window <= 0 || prompt == null) return null;
  return { prompt, reply: step.response?.evalCount ?? fill?.reply ?? 0, window };
}

export function knotsOf(steps: TraceStep[], offset = 0): Knot[] {
  const out: Knot[] = [];
  for (const step of steps) {
    if (step.kind !== "model") continue;
    const used = tokens(step);
    if (!used) continue;
    const { start, end } = stepWindow(step);
    out.push({ at: offset + start, level: Math.min(1, used.prompt / used.window) });
    out.push({ at: offset + end, level: Math.min(1, (used.prompt + used.reply) / used.window) });
  }
  return out.sort((a, b) => a.at - b.at);
}

/** Eases between knots and stays level before the first and after the last. */
export function levelAt(knots: Knot[], at: number): number {
  const first = knots[0];
  if (!first) return 0;
  if (at <= first.at) return first.level;
  let low = 0;
  let high = knots.length;
  while (high - low > 1) {
    const mid = (low + high) >> 1;
    if (knots[mid]!.at <= at) low = mid;
    else high = mid;
  }
  const a = knots[low]!;
  const b = knots[low + 1];
  if (!b) return a.level;
  const u = (at - a.at) / Math.max(b.at - a.at, 1e-6);
  return a.level + (b.level - a.level) * u * u * (3 - 2 * u);
}

function busyOf(kind: string): Busy | null {
  switch (kind) {
    case "permission":
      return "you";
    case "subagent":
      return "subagent";
    case "tool":
    case "tool_call":
    case "tool_result":
    case "hook":
      return "tool";
    case "model":
      return "model";
    case "check":
    case "verify":
    case "image_review":
      return "verify";
    default:
      return null;
  }
}

/** First wins where steps overlap: a delegate call lasts as long as the subagent it started. */
const PRIORITY: Busy[] = ["you", "subagent", "tool", "model", "verify"];

/** Splits the run into stretches that never overlap, so their lengths can be added up. */
export function spansOf(steps: TraceStep[]): Span[] {
  const raw: Span[] = [];
  const add = (list: TraceStep[], offset: number, onlyWaits: boolean) => {
    for (const step of list) {
      const busy = busyOf(step.kind);
      const { start, end } = stepWindow(step);
      if (busy && end > start && (!onlyWaits || busy === "you")) raw.push({ busy, start: offset + start, end: offset + end });
      if (step.children?.length) add(step.children, offset + start, true);
    }
  };
  add(steps, 0, false);
  const edges = [...new Set(raw.flatMap((span) => [span.start, span.end]))].sort((a, b) => a - b);
  const starts = [...raw].sort((a, b) => a.start - b.start);
  const out: Span[] = [];
  let open: Span[] = [];
  let next = 0;
  for (let i = 0; i + 1 < edges.length; i += 1) {
    const from = edges[i]!;
    const to = edges[i + 1]!;
    while (next < starts.length && starts[next]!.start <= from) open.push(starts[next++]!);
    open = open.filter((span) => span.end > from);
    const busy = PRIORITY.find((kind) => open.some((span) => span.busy === kind));
    if (!busy) continue;
    const last = out[out.length - 1];
    if (last && last.busy === busy && last.end === from) last.end = to;
    else out.push({ busy, start: from, end: to });
  }
  return out;
}

export function totals(spans: Span[]): { busy: Busy; ms: number }[] {
  const order: Busy[] = ["model", "tool", "subagent", "you", "verify"];
  return order
    .map((busy) => ({ busy, ms: spans.reduce((sum, span) => sum + (span.busy === busy ? span.end - span.start : 0), 0) }))
    .filter((item) => item.ms > 0);
}

function markOf(step: TraceStep, lane: Lane, shortened: boolean): Pick<Mark, "label" | "tone" | "rank" | "curl"> | null {
  const parts = step.title.split(" · ");
  switch (step.kind) {
    case "permission":
      return step.durationMs == null ? null : { label: `${step.title}, ${formatMsShort(step.durationMs)}`, tone: "you", rank: 2, curl: false };
    case "tool_result":
      return parts[parts.length - 1] === "failed" ? { label: `${parts[1] ?? "Tool"} failed`, tone: "repair", rank: 1, curl: false } : null;
    case "repair":
      return { label: parts[0] === "Repair" && parts[1] ? parts[1] : step.title, tone: lane, rank: 1, curl: true };
    case "guard":
      return { label: step.title, tone: lane, rank: 0, curl: true };
    case "handoff":
      return { label: step.title, tone: lane, rank: 0, curl: false };
    case "subagent":
      // With its own steps it gets its own land, which carries the name.
      return step.children?.length ? null : { label: parts[1] ?? step.title, tone: lane, rank: 2, curl: false };
    case "check":
    case "image_review":
      return { label: step.title, tone: lane, rank: 3, curl: false };
    case "completion":
      return step.body.startsWith("Run finished") ? null : { label: step.body.split(" · ")[0] || step.title, tone: "repair", rank: 0, curl: false };
    case "model":
      if (step.context?.truncated) return { label: "Window overflowed", tone: "repair", rank: 0, curl: false };
      return shortened ? { label: "Older output shortened", tone: "setup", rank: 2, curl: false } : null;
    default:
      return null;
  }
}

export function landOf(steps: TraceStep[]): Land {
  const visible = visibleSteps(steps);
  let start = Infinity;
  let end = 0;
  const marks: Mark[] = [];
  const branches: Branch[] = [];
  const rowEnds: number[] = [];
  let compacted = false;
  visible.forEach(({ step, lane }, cursor) => {
    const window = stepWindow(step);
    start = Math.min(start, window.start);
    end = Math.max(end, window.end);
    const mark = markOf(step, lane, Boolean(step.context?.compacted) && !compacted);
    // A model step marks its start, which is when the shortened prompt was sent.
    if (mark) marks.push({ ...mark, cursor, at: step.kind === "model" ? window.start : (window.start + window.end) / 2 });
    if (step.kind === "model") compacted = Boolean(step.context?.compacted);
    if (step.children?.length) {
      let row = rowEnds.findIndex((edge) => edge <= window.start);
      if (row < 0) row = Math.min(rowEnds.length, MAX_ROWS - 1);
      rowEnds[row] = Math.max(rowEnds[row] ?? 0, window.end);
      branches.push({
        cursor,
        name: step.title.split(" · ")[1] ?? step.title,
        start: window.start,
        end: window.end,
        knots: knotsOf(step.children, window.start),
        row,
      });
    }
  });
  if (!Number.isFinite(start)) start = 0;
  return { start, end: Math.max(end, start + 1), spans: spansOf(steps), knots: knotsOf(steps), marks, branches };
}

export interface Scale {
  x: (at: number) => number;
  at: (x: number) => number;
  /** Waits drawn shorter than they were. */
  cut: Span[];
}

/** One wait for the person never takes more room than this share of everything else. */
const WAIT_SHARE = 0.25;

/** Time to x. Even, except that a long wait for the person is drawn short so the work stays readable. */
export function scaleOf(land: Land, left: number, right: number): Scale {
  const waits = land.spans.filter((span) => span.busy === "you");
  const work = land.end - land.start - waits.reduce((sum, span) => sum + span.end - span.start, 0);
  const cap = Math.max(work * WAIT_SHARE, 1);
  const stops = [{ at: land.start, d: 0 }];
  const cut: Span[] = [];
  let d = 0;
  let at = land.start;
  const go = (to: number, length: number) => {
    if (to <= at) return;
    d += length;
    at = to;
    stops.push({ at, d });
  };
  for (const wait of waits) {
    go(wait.start, wait.start - at);
    const length = wait.end - wait.start;
    if (length > cap) cut.push(wait);
    go(wait.end, Math.min(length, cap));
  }
  go(land.end, land.end - at);
  const unit = (right - left) / Math.max(d, 1e-6);
  const between = (value: number, from: "at" | "d", to: "at" | "d") => {
    let i = 1;
    while (i < stops.length - 1 && stops[i]![from] < value) i += 1;
    const a = stops[i - 1]!;
    const b = stops[i] ?? a;
    const u = b[from] === a[from] ? 0 : (value - a[from]) / (b[from] - a[from]);
    return a[to] + (b[to] - a[to]) * Math.min(1, Math.max(0, u));
  };
  return { x: (value) => left + between(value, "at", "d") * unit, at: (x) => between((x - left) / unit, "d", "at"), cut };
}

const TICKS = [100, 200, 500, 1000, 2000, 5000, 10_000, 20_000, 30_000, 60_000, 120_000, 300_000, 600_000, 1_800_000, 3_600_000];

export function ticksOf(land: Land, scale: Scale, width: number): { x: number; label: string }[] {
  const cut = scale.cut.reduce((sum, span) => sum + span.end - span.start, 0);
  const span = land.end - land.start - cut;
  const step = TICKS.find((size) => span / size <= Math.max(2, width / 110)) ?? TICKS[TICKS.length - 1]!;
  const out: { x: number; label: string }[] = [];
  let last = -Infinity;
  const count = Math.min(Math.floor(land.end / step), 5000);
  for (let i = 0; i <= count; i += 1) {
    const at = i * step;
    if (at < land.start && i > 0) continue;
    if (scale.cut.some((wait) => at > wait.start && at < wait.end)) continue;
    const x = scale.x(at);
    if (x - last < 56 || x > width - 24) continue;
    last = x;
    out.push({ x, label: i === 0 ? "Start" : step < 1000 ? `${(at / 1000).toFixed(1)} s` : formatMsShort(at) });
  }
  return out;
}

export interface PlacedMark extends Mark {
  x: number;
  /** Null when there was no room; the dot is still drawn. */
  text: { x: number; row: number } | null;
}

interface Slot {
  x: number;
  from: number;
  to: number;
}

/**
 * Stacks labels so none touch and no leader line crosses another label. Leaders drop from their
 * label to the ground, so a label that spans another's leader has to sit above that label.
 * Returns rows counted from the bottom, or null when it takes more than `rows`.
 */
function stack(slots: Slot[], rows: number): number[] | null {
  const over: [above: number, below: number][] = [];
  slots.forEach((a, i) =>
    slots.forEach((b, j) => {
      if (i === j) return;
      const spans = b.x >= a.from && b.x <= a.to;
      const touches = a.from < b.to && b.from < a.to;
      const spanned = a.x >= b.from && a.x <= b.to;
      if (spans || (touches && !spanned && i < j)) over.push([i, j]);
    }),
  );
  const level = slots.map(() => 0);
  for (let changed = true; changed; ) {
    changed = false;
    for (const [above, below] of over) {
      if (level[above]! > level[below]!) continue;
      level[above] = level[below]! + 1;
      if (level[above]! >= rows) return null;
      changed = true;
    }
  }
  return level;
}

/** A run with more marks than this keeps only its dots for the rest. */
const MOST_LABELS = 24;

/** Fits labels into rows, the important ones first. */
export function placeMarks(marks: Mark[], x: (at: number) => number, width: number, rows: number, measure = (label: string) => label.length * 6.7 + 14): PlacedMark[] {
  const placed: PlacedMark[] = marks.map((mark) => ({ ...mark, x: x(mark.at), text: null }));
  let kept: { mark: PlacedMark; slot: Slot }[] = [];
  let levels: number[] = [];
  for (const mark of [...placed].sort((a, b) => a.rank - b.rank || a.at - b.at)) {
    if (kept.length >= MOST_LABELS) break;
    const size = measure(mark.label);
    if (size > width) continue;
    const from = Math.max(0, Math.min(mark.x + 7, width - size));
    const next = [...kept, { mark, slot: { x: mark.x, from, to: from + size } }];
    const fit = stack(next.map((item) => item.slot), rows);
    if (!fit) continue;
    kept = next;
    levels = fit;
  }
  const highest = Math.max(0, ...levels);
  kept.forEach(({ mark, slot }, i) => {
    mark.text = { x: slot.from, row: highest - levels[i]! };
  });
  return placed;
}

/** The step a click at this time means: the shortest one covering it, or else the closest. */
export function stepAt(steps: TraceStep[], at: number): number {
  let best = 0;
  let distance = Infinity;
  let length = Infinity;
  visibleSteps(steps).forEach(({ step }, cursor) => {
    const { start, end } = stepWindow(step);
    if (end === start) return;
    const away = at < start ? start - at : at > end ? at - end : 0;
    if (away < distance || (away === distance && end - start < length)) {
      best = cursor;
      distance = away;
      length = end - start;
    }
  });
  return best;
}
