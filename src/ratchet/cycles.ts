import { useEffect, useRef } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CycleStatus, RatchetCycle, RatchetNightPlan, RatchetOverview } from "../api";

/** Calls `fn` when the app saves a cycle, or a run starts, stops or ends. */
export interface RatchetEvent {
  project: string;
  ended?: string;
  night?: boolean;
  cycles?: number;
  kept?: number;
}

export function useRatchetChanged(fn: (e: RatchetEvent) => void) {
  const ref = useRef(fn);
  ref.current = fn;
  useEffect(() => {
    if (!isTauri()) return;
    const off = listen<RatchetEvent>("ratchet-changed", (e) => ref.current(e.payload));
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, []);
}

export const STATUS_LABEL: Record<CycleStatus, string> = {
  running: "Running",
  kept: "Kept · waiting for you",
  rejected: "Not kept",
  stopped: "Stopped",
  failed: "Failed",
  applied: "Applied",
  discarded: "Discarded",
};

export const isCode = (c: RatchetCycle) => !!c.goalId;
export const shortModel = (key: string) => key.replace(/^[^:]+::/, "");

/** What one score rule draws: runs passed before and after, out of the same number. */
export interface ScoreRuleData {
  model: string;
  before: number;
  after: number;
  runs: number;
}

interface ModelLine {
  model: string;
  baseline: { passed: number; runs: number };
  candidate: { passed: number; runs: number };
  heldOut?: { ok: boolean } | null;
}

/** "qwen4 5/8 → 7/8" per model, from the cycle's last fitness tier. Mirrors `ratchet::score_lines`. */
export function scoreLines(c: RatchetCycle): { text: string; better: boolean | null; heldOut: boolean | null; rule?: ScoreRuleData }[] {
  // Your own project: one line per command, before and after.
  const f = c.fitness as { kind?: string; deltas?: { text: string; verdict: string }[] } | null;
  if (f && !Array.isArray(f) && f.kind === "commands") {
    return (f.deltas ?? []).map((d) => ({ text: d.text, better: d.verdict === "same" ? null : d.verdict === "better", heldOut: null }));
  }
  if (!Array.isArray(c.fitness) || c.fitness.length === 0) return [];
  const last = c.fitness[c.fitness.length - 1] as { tier?: { level?: number }; comparison?: { models?: ModelLine[] } };
  return (last.comparison?.models ?? []).map((m) => {
    const b = m.baseline ?? { passed: 0, runs: 0 };
    const k = m.candidate ?? { passed: 0, runs: 0 };
    return {
      text: `${shortModel(m.model)} ${b.passed}/${b.runs} → ${k.passed}/${k.runs}`,
      better: k.passed === b.passed ? null : k.passed > b.passed,
      heldOut: m.heldOut ? m.heldOut.ok : null,
      // A rule compares like with like: both sides must have had the same runs.
      ...(k.runs > 0 && k.runs === b.runs ? { rule: { model: shortModel(m.model), before: b.passed, after: k.passed, runs: k.runs } } : {}),
    };
  });
}

/** One command before and after, for your own project's cycles (`ratchet_project::Delta`). */
export interface CommandDelta {
  id: string;
  name: string;
  gate: boolean;
  before: { passed: boolean; value: number | null; values?: number[] } | null;
  after: { passed: boolean; value: number | null; values?: number[] } | null;
  verdict: "better" | "worse" | "same";
  text: string;
}

/** A project cycle's commands, before and after; empty for bench cycles. */
export function commandDeltas(c: RatchetCycle): CommandDelta[] {
  const f = c.fitness as { kind?: string; deltas?: CommandDelta[] } | null;
  return f && !Array.isArray(f) && f.kind === "commands" ? (f.deltas ?? []) : [];
}

/** A reading in a table cell: the number when there is one, else passing or failing. */
export function reading(r: CommandDelta["before"]): string {
  if (!r) return "didn't run";
  if (!r.passed) return "failing";
  if (r.value === null) return "passing";
  const n = Number.isInteger(r.value) ? String(r.value) : r.value.toFixed(1);
  return r.values && r.values.length > 1 ? `${n} (${r.values.length} runs)` : n;
}

/** What changed, in one line: settings for tune, files for code. */
export function changeLine(c: RatchetCycle): string {
  if (c.files.length) {
    const names = c.files.map((f) => f.split("/").pop() ?? f);
    const shown = names.slice(0, 3).join(", ");
    return `${c.files.length} file${c.files.length === 1 ? "" : "s"}: ${shown}${names.length > 3 ? ` and ${names.length - 3} more` : ""}`;
  }
  const changes = Object.entries(c.changes);
  if (changes.length) return changes.map(([k, v]) => `${k.replace(/_/g, " ")} → ${v.length > 40 ? `${v.slice(0, 40)}…` : v}`).join(", ");
  return "";
}

export function minutes(seconds: number): string {
  if (seconds < 60) return seconds > 0 ? "under a minute" : "";
  const m = Math.round(seconds / 60);
  if (m < 90) return `${m} min`;
  return `${(m / 60).toFixed(1).replace(/\.0$/, "")} h`;
}

/** The Home line: what ran lately and what waits. Null when there's nothing to say. */
export function overviewLine(o: RatchetOverview): string | null {
  const waiting = o.review.reduce((n, r) => n + r.count, 0);
  if (o.running) return `Trying “${o.running.itemTitle}” in ${o.runningProject ?? "a project"}.${waiting ? ` ${waiting} ready for review.` : ""}`;
  if (o.recent) {
    const ran = `Ran ${o.recent} cycle${o.recent === 1 ? "" : "s"} in the last day`;
    const kept = o.recentKept ? `, ${o.recentKept} kept` : ", none kept";
    return `${ran}${kept}.${waiting ? ` ${waiting} ready for review.` : ""}`;
  }
  if (waiting) return `${waiting} change${waiting === 1 ? "" : "s"} ready for review.`;
  return null;
}

/** Day heading for the logbook, such as "Wednesday, December 18". */
export function dayOf(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}

const DAY = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/** "Sun–Thu" for runs of days, else a list. */
export function dayRange(days: number[]): string {
  const d = [...new Set(days)].filter((x) => x >= 0 && x < 7).sort();
  if (d.length === 7) return "every night";
  if (d.length === 0) return "no nights";
  const runs: string[] = [];
  let start = d[0];
  for (let i = 1; i <= d.length; i++) {
    if (i < d.length && d[i] === d[i - 1] + 1) continue;
    const end = d[i - 1];
    runs.push(end - start >= 2 ? `${DAY[start]}–${DAY[end]}` : end === start ? DAY[start] : `${DAY[start]}, ${DAY[end]}`);
    if (i < d.length) start = d[i];
  }
  return runs.join(", ");
}

/** "Sun–Thu from 02:00, up to 6 h, after Sleep, plugged in". */
export function nightLine(p: RatchetNightPlan): string {
  const hours = `up to ${p.hours % 1 ? p.hours.toFixed(1) : p.hours} h`;
  return [`${dayRange(p.nights)} from ${p.start}`, hours, p.afterSleep ? "after Sleep" : "", p.acOnly ? "plugged in" : ""].filter(Boolean).join(", ");
}

/** The notification when a night run ends. */
export function nightNotice(e: RatchetEvent): { title: string; body: string } | null {
  if (!e.night || !e.cycles) return null;
  return {
    title: `Ratchet ran ${e.cycles} cycle${e.cycles === 1 ? "" : "s"}`,
    body: e.kept ? `${e.kept} ready for your review.` : "Nothing kept this time. The logbook says why.",
  };
}
