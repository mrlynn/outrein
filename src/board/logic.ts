import type { BoardRow } from "../api";

export type BoardSortKey =
  | "model"
  | "quant"
  | "tokensPerSecond"
  | "ttftMs"
  | "memoryBytes"
  | "probeScore"
  | "whPerPassed"
  | "lastRun";

export type SortDir = "asc" | "desc";

/** Rows that fit this machine and score at least `minScore` (0 to 1). */
export function filterBoard(rows: BoardRow[], fits: boolean, minScore: number | null): BoardRow[] {
  return rows.filter((row) => {
    if (fits && !row.fits) return false;
    if (minScore != null && row.probeScore < minScore) return false;
    return true;
  });
}

function textCompare(a: string, b: string, dir: SortDir): number {
  const cmp = a.localeCompare(b);
  return dir === "asc" ? cmp : -cmp;
}

function numberCompare(a: number | null, b: number | null, dir: SortDir): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  const cmp = a - b;
  return dir === "asc" ? cmp : -cmp;
}

export function sortBoard(rows: BoardRow[], key: BoardSortKey, dir: SortDir): BoardRow[] {
  const copy = [...rows];
  copy.sort((a, b) => {
    switch (key) {
      case "model":
        return textCompare(a.model, b.model, dir) || textCompare(a.quant, b.quant, "asc");
      case "quant":
        return textCompare(a.quant, b.quant, dir) || textCompare(a.model, b.model, "asc");
      case "tokensPerSecond":
        return numberCompare(a.tokensPerSecond, b.tokensPerSecond, dir);
      case "ttftMs":
        return numberCompare(a.ttftMs, b.ttftMs, dir);
      case "memoryBytes":
        return numberCompare(a.memoryBytes, b.memoryBytes, dir);
      case "probeScore":
        return numberCompare(a.probeScore, b.probeScore, dir) || textCompare(a.model, b.model, "asc");
      case "whPerPassed":
        return numberCompare(a.whPerPassed, b.whPerPassed, dir) || textCompare(a.model, b.model, "asc");
      case "lastRun":
        return textCompare(a.lastRun, b.lastRun, dir);
      default: {
        const unexpected: never = key;
        return unexpected;
      }
    }
  });
  return copy;
}

export function formatTtft(ms: number | null): string {
  if (ms == null || !Number.isFinite(ms)) return "unknown";
  if (ms >= 1000) return `${(ms / 1000).toFixed(1)} s`;
  return `${Math.round(ms)} ms`;
}

export function formatTps(value: number | null): string {
  if (value == null || !Number.isFinite(value)) return "unknown";
  return value.toFixed(1);
}

export function formatScore(score: number): string {
  return `${Math.round(Math.max(0, Math.min(1, score)) * 100)}`;
}
