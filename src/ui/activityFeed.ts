import type { ActivityFeed, ActivityNeed, ActivityRecord, Job } from "../api";

export const EMPTY_FEED: ActivityFeed = { running: [], needs: [], done: [], badge: 0 };

export type KindFilter = "all" | "chats" | "recipes" | "models" | "dreams" | "other";

const CHAT_KINDS = new Set(["chat", "goal", "call", "project", "quickAsk", "notes"]);
const RECIPE_KINDS = new Set(["recipe"]);
const MODEL_KINDS = new Set(["download", "imageDownload", "listenDownload", "kits", "probes", "lab", "bakeoff", "recall", "prove", "fitness"]);
const DREAM_KINDS = new Set(["sleep"]);

export function kindGroup(kind: string): KindFilter {
  if (CHAT_KINDS.has(kind)) return "chats";
  if (RECIPE_KINDS.has(kind)) return "recipes";
  if (MODEL_KINDS.has(kind)) return "models";
  if (DREAM_KINDS.has(kind)) return "dreams";
  return "other";
}

export function matchesQuery(text: string, q: string): boolean {
  return !q || text.toLowerCase().includes(q);
}

export function filterFeed(feed: ActivityFeed, query: string, kind: KindFilter): ActivityFeed {
  const q = query.trim().toLowerCase();
  const keep = (item: { kind: string; title: string; detail?: string; summary?: string; reason?: string }) =>
    (kind === "all" || kindGroup(item.kind) === kind) &&
    matchesQuery(`${item.title} ${item.detail ?? ""} ${item.summary ?? ""} ${item.reason ?? ""}`, q);
  return {
    running: feed.running.filter(keep),
    needs: feed.needs.filter(keep),
    done: feed.done.filter(keep),
    badge: feed.badge,
  };
}

export function dayLabel(ms: number, now = Date.now()): string {
  const day = new Date(ms);
  const today = new Date(now);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diff = (start(today) - start(day)) / 86_400_000;
  if (diff === 0) return "Today";
  if (diff === 1) return "Yesterday";
  return day.toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" });
}

export function groupByDay(done: ActivityRecord[], now = Date.now()): { label: string; items: ActivityRecord[] }[] {
  const groups: { label: string; items: ActivityRecord[] }[] = [];
  for (const item of done) {
    const label = dayLabel(item.endedAt ?? item.startedAt, now);
    const last = groups[groups.length - 1];
    if (last?.label === label) last.items.push(item);
    else groups.push({ label, items: [item] });
  }
  return groups;
}

export function duration(startedAt: number, endedAt: number | null, now = Date.now()): string {
  const ms = Math.max(0, (endedAt ?? now) - startedAt);
  const min = Math.floor(ms / 60_000);
  if (min < 1) return "Less than a minute";
  if (min < 60) return `${min} min`;
  return min % 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${Math.floor(min / 60)} h`;
}

export function outcomeLabel(item: ActivityRecord): string {
  switch (item.outcome) {
    case "failed":
      return "Failed";
    case "stopped":
      return "Stopped";
    case "interrupted":
      return "Stopped when Outrein quit";
    case "done":
      return "Done";
    default:
      return "Done";
  }
}

export function jobAsNeed(job: Job): ActivityNeed {
  return {
    id: job.id,
    kind: job.kind,
    title: job.title,
    detail: job.detail,
    chatId: job.chatId,
    projectId: job.projectId,
    recipeRunId: null,
    action: job.askId ? "allow" : "open",
    askId: job.askId ?? null,
  };
}
