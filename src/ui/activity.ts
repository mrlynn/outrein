/**
 * Everything Outrein is doing right now, shared by the sidebar's status line
 * and the Running Now panel. The app is asked every few seconds rather than
 * told, because work started in a terminal can't tell this window about itself.
 */
import { useEffect, useSyncExternalStore } from "react";
import { api, formatBytes, type ActivityNow, type Job } from "../api";
import { listening } from "./listen";
import { engineDownload } from "./engineDownload";
import { modelTests } from "./modelTests";
import { runState } from "../runState";

/** While the panel is open, and while it isn't. */
const OPEN_MS = 1000;
const QUIET_MS = 4000;

const NOTHING: ActivityNow = { jobs: [], loaded: [] };
let now: ActivityNow = NOTHING;
let sent = JSON.stringify(NOTHING);
const watchers = new Set<() => void>();

export const activity = {
  get: () => now,
  set(next: ActivityNow) {
    const key = JSON.stringify(next);
    if (key === sent) return;
    sent = key;
    now = next;
    watchers.forEach((w) => w());
  },
  subscribe(w: () => void) {
    watchers.add(w);
    return () => void watchers.delete(w);
  },
  async refresh() {
    const next = await api.activityNow().catch(() => null);
    if (next) activity.set({ ...next, jobs: next.jobs.map(named) });
  },
};

/** The engine knows a download by its file; the person picked "Qwen3 8B". */
function named(job: Job): Job {
  const d = engineDownload.get();
  return d && job.kind === "download" && d.request.name === job.title ? { ...job, title: d.label } : job;
}

export const useActivity = () => useSyncExternalStore(activity.subscribe, activity.get);
/** Only what the status line says, so it doesn't redraw for every step. */
export const useActivityLabel = () => useSyncExternalStore(activity.subscribe, () => label(now.jobs));
export const useActivityCount = () => useSyncExternalStore(activity.subscribe, () => now.jobs.length);

/** Keeps the list fresh. Mounted once, by the app. */
export function useActivityUpdates(open: boolean) {
  useEffect(() => {
    const look = () => void activity.refresh();
    const tick = () => {
      if (!document.hidden) look();
    };
    look();
    const timer = setInterval(tick, open ? OPEN_MS : QUIET_MS);
    document.addEventListener("visibilitychange", tick);
    // What this window starts and ends itself shows at once.
    let soon: ReturnType<typeof setTimeout> | undefined;
    let last = "";
    const started = () => {
      const key = [[...runState.get().running].join(), !!engineDownload.get(), listening.get()?.phase, modelTests.get().running?.stopping].join("|");
      if (key === last) return;
      last = key;
      clearTimeout(soon);
      soon = setTimeout(look, 150);
    };
    const offs = [runState.subscribe(started), engineDownload.subscribe(started), listening.subscribe(started), modelTests.subscribe(started)];
    return () => {
      clearInterval(timer);
      clearTimeout(soon);
      document.removeEventListener("visibilitychange", tick);
      offs.forEach((off) => off());
    };
  }, [open]);
}

/** The status line: what waits for the person, the one thing running, or how many. Empty when all is quiet. */
export function label(jobs: Job[]): string {
  const waiting = jobs.filter((j) => j.state === "waiting").length;
  if (waiting) return `${waiting} waiting for you`;
  if (jobs.length === 1) return jobs[0].kind === "download" ? `Downloading ${jobs[0].title}` : jobs[0].title;
  return jobs.length ? `${jobs.length} running` : "";
}

/** "12 of 36", or "1.2 GB of 4.4 GB". */
export function howFar({ done, total, unit }: Job): string {
  if (done === null || !total) return "";
  return unit === "bytes" ? `${formatBytes(done)} of ${formatBytes(total)}` : `${done} of ${total}`;
}

/** "Just started", "4 min", "2 h 5 min". */
export function howLong(startedAt: number | null, at = Date.now()): string {
  if (startedAt === null) return "";
  const min = Math.floor((at - startedAt) / 60_000);
  if (min < 1) return "Just started";
  if (min < 60) return `${min} min`;
  return min % 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${Math.floor(min / 60)} h`;
}

/** Whether there is a page to go to for it. */
export function opens(job: Job): boolean {
  switch (job.kind) {
    case "chat":
    case "recipe":
    case "goal":
    case "call":
    case "notes":
      return !!job.chatId;
    case "ratchet":
    case "measure":
    case "project":
      return !!job.projectId;
    case "kits":
    case "fitness":
    case "quickAsk":
    case "index":
    case "listenDownload":
    case "import":
    case "assistant":
      return false;
    case "prove":
      return !job.terminal;
    case "download":
    case "imageDownload":
    case "sleep":
    case "lab":
    case "bakeoff":
    case "recall":
    case "replay":
    case "backup":
    case "probes":
      return true;
    default: {
      const _never: never = job.kind;
      return _never;
    }
  }
}
