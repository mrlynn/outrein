/** What the Meetings page says about a call, and which calls it shows. */
import type { MeetingFound, MeetingRow } from "../api";

export type When = "any" | "week" | "month" | "year";

export const WHEN: { id: When; label: string }[] = [
  { id: "any", label: "Any time" },
  { id: "week", label: "Last 7 days" },
  { id: "month", label: "Last 30 days" },
  { id: "year", label: "Last 12 months" },
];

const DAYS: Record<Exclude<When, "any">, number> = { week: 7, month: 30, year: 365 };

const midnight = (at: Date) => new Date(at.getFullYear(), at.getMonth(), at.getDate());
/** Whole days before today, by the calendar rather than by 24 hours. */
const daysAgo = (iso: string, now: Date) => Math.round((midnight(now).getTime() - midnight(new Date(iso)).getTime()) / 86_400_000);

/** The heading a call goes under. */
export function dayLabel(iso: string, now = new Date()): string {
  const days = daysAgo(iso, now);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return "Last 7 days";
  return new Date(iso).toLocaleDateString(undefined, { month: "long", year: "numeric" });
}

/** Rows come newest first, so each heading holds one run of them. */
export function byDay(rows: MeetingRow[], now = new Date()): { label: string; rows: MeetingRow[] }[] {
  const groups: { label: string; rows: MeetingRow[] }[] = [];
  for (const row of rows) {
    const label = dayLabel(row.startedAt, now);
    const last = groups[groups.length - 1];
    if (last?.label === label) last.rows.push(row);
    else groups.push({ label, rows: [row] });
  }
  return groups;
}

/** "47 min", "1 h 34 min". */
export function howLong(seconds: number): string {
  const min = Math.round(seconds / 60);
  if (min < 1) return "Less than a minute";
  if (min < 60) return `${min} min`;
  return min % 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${Math.floor(min / 60)} h`;
}

/** "You, Dana and 2 other people", or null when the voices weren't told apart. */
export function whoWasThere(row: Pick<MeetingRow, "people" | "unnamed">): string | null {
  const names = ["You", ...row.people];
  if (row.unnamed > 0) names.push(row.unnamed === 1 ? "1 other person" : `${row.unnamed} other people`);
  if (names.length === 1) return null;
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** The app's name; a call picked as "whatever plays" has none. */
export const appName = (row: Pick<MeetingRow, "app">) => (row.app === "call" ? null : row.app);

export function startTime(iso: string): string {
  return new Date(iso).toLocaleString(undefined, { weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
}

/** Everyone named in any call, for the filter. */
export function everyone(rows: MeetingRow[]): string[] {
  return [...new Set(rows.flatMap((r) => r.people))].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
}

export interface Filters {
  person: string | null;
  project: string | null;
  when: When;
}

export const NO_FILTERS: Filters = { person: null, project: null, when: "any" };

export function matches(row: MeetingRow, f: Filters, now = new Date()): boolean {
  return (
    (!f.person || row.people.includes(f.person)) &&
    (!f.project || row.projectId === f.project) &&
    (f.when === "any" || daysAgo(row.startedAt, now) < DAYS[f.when])
  );
}

export interface Hit {
  row: MeetingRow;
  /** What was said; null when only the title or a name matched. */
  found: MeetingFound | null;
}

/** Calls named after the words first, then calls where they were said, best first. */
export function hits(rows: MeetingRow[], found: MeetingFound[], query: string): Hit[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const said = new Map(found.map((f) => [f.conversationId, f]));
  const named = rows.filter((r) => {
    const text = [r.title, ...r.people].join(" ").toLowerCase();
    return words.every((w) => text.includes(w));
  });
  const byId = new Map(rows.map((r) => [r.conversationId, r]));
  const rest = found.flatMap((f) => {
    const row = byId.get(f.conversationId);
    return row && !named.includes(row) ? [row] : [];
  });
  return [...named, ...rest].map((row) => ({ row, found: said.get(row.conversationId) ?? null }));
}
