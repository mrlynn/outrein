import type { ProbeSession } from "../api";

/** How well one model points, from its latest "Can click" probe results. */
export interface CanClick {
  model: string;
  hits: number;
  tried: number;
  /** Median time per answer, in milliseconds. */
  medianMs: number;
}

/**
 * The latest result of each point probe for each model, across saved test
 * sessions, folded into hits out of tried. Newest session wins per probe.
 */
export function canClick(sessions: ProbeSession[]): Map<string, CanClick> {
  const latest = new Map<string, { passed: boolean; ms: number; at: string }>();
  for (const s of sessions) {
    for (const r of s.results) {
      if (r.category !== "computer_point" || r.error) continue;
      const key = `${r.model}\u0000${r.probeId}`;
      const have = latest.get(key);
      if (!have || have.at < s.createdAt) latest.set(key, { passed: r.passed, ms: r.latencyMs, at: s.createdAt });
    }
  }
  const byModel = new Map<string, { hits: number; times: number[] }>();
  for (const [key, v] of latest) {
    const model = key.split("\u0000")[0];
    const m = byModel.get(model) ?? { hits: 0, times: [] };
    if (v.passed) m.hits += 1;
    m.times.push(v.ms);
    byModel.set(model, m);
  }
  const out = new Map<string, CanClick>();
  for (const [model, m] of byModel) {
    const sorted = [...m.times].sort((a, b) => a - b);
    const mid = Math.floor(sorted.length / 2);
    const medianMs = sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
    out.set(model, { model, hits: m.hits, tried: m.times.length, medianMs });
  }
  return out;
}

/** The best tested pointer: most hits as a share, then fastest. */
export function bestPointer(scores: Map<string, CanClick>): CanClick | null {
  let best: CanClick | null = null;
  for (const s of scores.values()) {
    if (s.hits === 0) continue;
    if (
      !best ||
      s.hits / s.tried > best.hits / best.tried ||
      (s.hits / s.tried === best.hits / best.tried && s.medianMs < best.medianMs)
    )
      best = s;
  }
  return best;
}

export function describeCanClick(s: CanClick): string {
  const secs = s.medianMs >= 1000 ? `${(s.medianMs / 1000).toFixed(1)} s` : `${Math.round(s.medianMs)} ms`;
  return `Can click ${s.hits}/${s.tried} · ${secs}`;
}
