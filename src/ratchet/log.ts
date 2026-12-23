import type { RatchetLogLine } from "../api";

/** What the log says is happening now: the part it is in, and the step. */
export interface LogNow {
  stage: string;
  step: RatchetLogLine | null;
  /** Bench tasks finished and in all, for the part it is in. */
  done: number;
  total: number;
}

export function logNow(lines: RatchetLogLine[]): LogNow {
  const from = lines.map((l) => l.kind).lastIndexOf("stage");
  const part = lines.slice(from + 1);
  const counted = part.filter((l) => l.total);
  return {
    stage: from < 0 ? "" : lines[from].text,
    step: part.filter((l) => l.state === "running").pop() ?? null,
    done: counted.filter((l) => l.state !== "running").length,
    total: counted.length ? (counted[counted.length - 1].total ?? 0) : 0,
  };
}

/** "4s", "2m 05s", "1h 04m": how long a step has run or took. */
export function took(from: string, to: string | number): string {
  const s = Math.max(0, Math.floor((new Date(to).getTime() - new Date(from).getTime()) / 1000));
  if (!Number.isFinite(s)) return "";
  if (s < 60) return `${s}s`;
  const two = (n: number) => String(n).padStart(2, "0");
  if (s < 3600) return `${Math.floor(s / 60)}m ${two(s % 60)}s`;
  return `${Math.floor(s / 3600)}h ${two(Math.floor((s % 3600) / 60))}m`;
}

/** The clock time of a line, such as "9:42:07 AM". */
export function clock(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit", second: "2-digit" });
}

/** The log as plain text, to copy. */
export function logText(lines: RatchetLogLine[]): string {
  return lines
    .map((l) => {
      if (l.kind === "stage") return `\n${clock(l.at)}  ${l.text}`;
      const count = l.total ? `[${l.n}/${l.total}] ` : "";
      const end = l.state === "running" ? "…" : [l.detail, l.endedAt && took(l.at, l.endedAt)].filter(Boolean).join(" · ");
      return `${clock(l.at)}    ${count}${l.text}${l.kind === "step" && end ? `  ${end}` : ""}`;
    })
    .join("\n")
    .trim();
}
