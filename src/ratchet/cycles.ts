import { useEffect, useRef } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CycleStatus, RatchetCycle, RatchetOverview } from "../api";

/** Calls `fn` when the app saves a cycle, or a run starts, stops or ends. */
export function useRatchetChanged(fn: (e: { project: string; ended?: string }) => void) {
  const ref = useRef(fn);
  ref.current = fn;
  useEffect(() => {
    if (!isTauri()) return;
    const off = listen<{ project: string; ended?: string }>("ratchet-changed", (e) => ref.current(e.payload));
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

interface ModelLine {
  model: string;
  baseline: { passed: number; runs: number };
  candidate: { passed: number; runs: number };
  heldOut?: { ok: boolean } | null;
}

/** "qwen4 5/8 → 7/8" per model, from the cycle's last fitness tier. Mirrors `ratchet::score_lines`. */
export function scoreLines(c: RatchetCycle): { text: string; better: boolean | null; heldOut: boolean | null }[] {
  if (!Array.isArray(c.fitness) || c.fitness.length === 0) return [];
  const last = c.fitness[c.fitness.length - 1] as { tier?: { level?: number }; comparison?: { models?: ModelLine[] } };
  return (last.comparison?.models ?? []).map((m) => {
    const b = m.baseline ?? { passed: 0, runs: 0 };
    const k = m.candidate ?? { passed: 0, runs: 0 };
    return {
      text: `${shortModel(m.model)} ${b.passed}/${b.runs} → ${k.passed}/${k.runs}`,
      better: k.passed === b.passed ? null : k.passed > b.passed,
      heldOut: m.heldOut ? m.heldOut.ok : null,
    };
  });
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
