import type { NightSummary } from "../api";

/** One line for the home screen from a night's summary: its first sentence, kept short. */
export function dreamLine(night: Pick<NightSummary, "summary" | "pending">): string {
  const first = night.summary.trim().split(/(?<=[.!?])\s+/)[0] ?? "";
  const line = first.length > 110 ? `${first.slice(0, 107).trimEnd()}…` : first;
  if (line) return line;
  return night.pending > 0 ? `${night.pending} memory change${night.pending === 1 ? "" : "s"} to review.` : "Last night's notes are ready.";
}
