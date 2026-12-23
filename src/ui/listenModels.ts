/**
 * The two models Pip needs to listen to a call. The app downloads them and
 * says how it goes, so every screen shows the same, also after a restart:
 * what came down is on disk.
 */
import { useSyncExternalStore } from "react";
import { api, type ListenModels } from "../api";

const DISMISSED_KEY = "outrein.listenModelsDismissed";

let now: ListenModels | null = null;
/** They landed while the app was open, and nobody has been told yet. */
let landed = false;
let dismissed = readDismissed();
const watchers = new Set<() => void>();
const tell = () => watchers.forEach((w) => w());

function readDismissed(): boolean {
  try {
    return localStorage.getItem(DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
}

function setDismissed(next: boolean) {
  dismissed = next;
  try {
    if (next) localStorage.setItem(DISMISSED_KEY, "1");
    else localStorage.removeItem(DISMISSED_KEY);
  } catch {
    // Without storage the note comes back at the next launch.
  }
}

export const allHere = (m: ListenModels) => m.models.every((x) => x.ready);

/** What is still to come, as one sum. A model that was here all along doesn't count. */
export function toCome(m: ListenModels) {
  const missing = m.models.filter((x) => !x.ready);
  return { done: missing.reduce((n, x) => n + x.done, 0), total: missing.reduce((n, x) => n + x.total, 0) };
}

/** Everything they take together. */
export const inAll = (m: ListenModels) => ({ done: m.models.reduce((n, x) => n + x.done, 0), total: m.models.reduce((n, x) => n + x.total, 0) });

export const listenModels = {
  get: () => now,
  set(next: ListenModels | null) {
    if (next?.running) {
      landed = false;
      if (dismissed) setDismissed(false);
    } else if (next && now?.running && allHere(next)) {
      landed = true;
    }
    now = next;
    tell();
  },
  /** Gets what is missing, or picks up where it stopped. */
  start: () => api.listenGetModels(),
  /** What came down is kept. */
  stop: () => api.listenStopModels(),
  /** Puts away the note about how it ended. */
  dismiss() {
    if (landed) landed = false;
    else setDismissed(true);
    tell();
  },
};

/** What the sidebar has to say about them, if anything. */
export type ListenModelsNews = { state: "running" | "paused" | "failed" | "ready"; models: ListenModels };

let last: ListenModelsNews | null = null;
function news(): ListenModelsNews | null {
  const next = work();
  if (next?.state !== last?.state || next?.models !== last?.models) last = next;
  return last;
}

function work(): ListenModelsNews | null {
  if (!now) return null;
  if (now.running) return { state: "running", models: now };
  if (allHere(now)) return landed ? { state: "ready", models: now } : null;
  if (dismissed) return null;
  if (now.error) return { state: "failed", models: now };
  // Never begun is nothing to report.
  return toCome(now).done > 0 ? { state: "paused", models: now } : null;
}

const subscribe = (w: () => void) => {
  watchers.add(w);
  return () => void watchers.delete(w);
};

export const useListenModels = () => useSyncExternalStore(subscribe, () => now);
export const useListenModelsNews = () => useSyncExternalStore(subscribe, news);
