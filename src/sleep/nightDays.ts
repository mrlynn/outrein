import type { NightSummary } from "../api";

/** Remembers whether the Nights column shows runs that read nothing. */
export const SHOW_EMPTY_RUNS_KEY = "outrein.journal.showEmptyRuns";

const EMPTY_SUMMARY = /^nothing new to read\.?$/i;
const LIVE = new Set(["running", "asleep", "drowsy"]);

export interface NightDay {
  id: string;
  label: string;
  nights: NightSummary[];
}

/** Local calendar day, so a run just after midnight stays on that local date. */
export function localDayKey(iso: string): string | null {
  const d = new Date(iso);
  if (Number.isNaN(+d)) return null;
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

export function dayLabel(dayKey: string, now = new Date()): string {
  if (dayKey === "undated") return "Undated";
  const [year, month, day] = dayKey.split("-").map(Number);
  const date = new Date(year, month - 1, day);
  if (Number.isNaN(+date)) return dayKey;
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const that = new Date(date.getFullYear(), date.getMonth(), date.getDate());
  const diff = Math.round((today.getTime() - that.getTime()) / 86_400_000);
  if (diff === 0) return "Today";
  if (diff === 1) return "Yesterday";
  return date.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" });
}

function statsKnown(n: NightSummary): boolean {
  return n.chats != null || n.messages != null || n.items != null;
}

function readNothing(n: NightSummary): boolean {
  if (statsKnown(n)) return (n.chats ?? 0) === 0 && (n.messages ?? 0) === 0 && (n.items ?? 0) === 0;
  const summary = n.summary.trim();
  return summary === "" || EMPTY_SUMMARY.test(summary);
}

/**
 * A run that finished with nothing read, nothing noticed, and no review waiting.
 * Failed, skipped, woken, live, and pending runs stay visible.
 */
export function isEmptyRun(n: NightSummary): boolean {
  if (n.status !== "done") return false;
  if (n.pending > 0 || n.error) return false;
  if (!readNothing(n)) return false;
  const summary = n.summary.trim();
  return summary === "" || EMPTY_SUMMARY.test(summary);
}

export function isLiveRun(n: NightSummary): boolean {
  return LIVE.has(n.status);
}

export function visibleRuns(nights: NightSummary[], showEmpty: boolean): NightSummary[] {
  return showEmpty ? nights : nights.filter((n) => !isEmptyRun(n));
}

/** Newest meaningful run, or the newest run when the day was entirely quiet. */
export function dayOpenId(nights: NightSummary[]): string | null {
  return nights.find((n) => !isEmptyRun(n))?.id ?? nights[0]?.id ?? null;
}

export function dayPending(nights: NightSummary[]): number {
  return nights.reduce((sum, n) => sum + n.pending, 0);
}

export function daySubtitle(nights: NightSummary[], showEmpty: boolean): string {
  if (nights.some(isLiveRun)) return "Still dreaming";
  const empty = nights.filter(isEmptyRun);
  const meaningful = nights.filter((n) => !isEmptyRun(n));
  if (!meaningful.length) return empty.length ? "Nothing new" : "No runs";
  const shown = showEmpty ? nights : meaningful;
  const chats = meaningful.reduce((sum, n) => sum + (n.chats ?? chatsFromSummary(n.summary)), 0);
  const parts = [`${shown.length} run${shown.length === 1 ? "" : "s"}`];
  if (chats > 0) parts.push(`${chats} chat${chats === 1 ? "" : "s"} read`);
  if (meaningful.some((n) => n.status === "failed")) parts.push("didn't finish");
  else if (meaningful.some((n) => n.status === "woken")) parts.push("woken early");
  else if (meaningful.some((n) => n.status === "skipped")) parts.push("didn't sleep");
  return parts.join(" · ");
}

function chatsFromSummary(summary: string): number {
  const match = summary.match(/Read (\d+) chats?/i);
  return match ? Number(match[1]) : 0;
}

export function weekCountLabel(days: number, pending: number): string {
  const dayWord = `${days} day${days === 1 ? "" : "s"}`;
  return pending > 0 ? `${dayWord}, ${pending} to review` : dayWord;
}

export function groupDays(nights: NightSummary[], now = new Date()): NightDay[] {
  const groups: NightDay[] = [];
  const index = new Map<string, NightDay>();
  const sorted = [...nights].sort((a, b) => (Date.parse(b.startedAt) || 0) - (Date.parse(a.startedAt) || 0) || a.id.localeCompare(b.id));
  for (const night of sorted) {
    const id = localDayKey(night.startedAt) ?? "undated";
    let day = index.get(id);
    if (!day) {
      day = { id, label: dayLabel(id, now), nights: [] };
      index.set(id, day);
      groups.push(day);
    }
    day.nights.push(night);
  }
  return groups;
}

export function readShowEmptyRuns(): boolean {
  try {
    return localStorage.getItem(SHOW_EMPTY_RUNS_KEY) === "1";
  } catch {
    return false;
  }
}

export function writeShowEmptyRuns(on: boolean) {
  try {
    localStorage.setItem(SHOW_EMPTY_RUNS_KEY, on ? "1" : "0");
  } catch {
    /* Preview and private mode can refuse storage. */
  }
}

export function runTimeLabel(night: NightSummary): string {
  const date = new Date(night.startedAt);
  const time = Number.isNaN(+date) ? night.startedAt : date.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  if (isLiveRun(night)) return `${time} · dreaming`;
  if (night.status === "failed") return `${time} · didn't finish`;
  if (night.status === "woken") return `${time} · woken early`;
  if (night.status === "skipped") return `${time} · skipped`;
  if (isEmptyRun(night)) return `${time} · nothing new`;
  return time;
}
