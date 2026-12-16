import { useEffect, useSyncExternalStore } from "react";
import { api, type Release, type ReleaseFeed } from "../api";

/** When the person last opened the New releases list. Rows after it are "new". */
export const SEEN_KEY = "openharness.releasesSeenAt";
/** Set to "off" to hide the home ticker. */
export const TICKER_KEY = "openharness.releaseTicker";

const REFRESH_MS = 6 * 60 * 60 * 1000;

export type Lens = "all" | "coding" | "vision" | "fits";

export const LENSES: { id: Lens; label: string }[] = [
  { id: "all", label: "All" },
  { id: "coding", label: "Coding" },
  { id: "vision", label: "Reads images" },
  { id: "fits", label: "Fits my memory" },
];

export function inLens(release: Release, lens: Lens): boolean {
  switch (lens) {
    case "all":
      return true;
    case "coding":
      return release.kinds.includes("coding");
    case "vision":
      return release.kinds.includes("vision");
    case "fits":
      return release.fit === "fits" || release.fit === "tight";
  }
}

const DAY = 24 * 60 * 60 * 1000;

/** "today", "yesterday", "3 days ago", "2 weeks ago". */
export function releaseAge(iso: string, now: number = Date.now()): string {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const days = Math.floor((now - then) / DAY);
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 14) return `${days} days ago`;
  const weeks = Math.floor(days / 7);
  if (weeks < 9) return `${weeks} weeks ago`;
  return `${Math.floor(days / 30)} months ago`;
}

export type AgeGroup = "This week" | "Earlier this month" | "Older";

export function ageGroup(iso: string, now: number = Date.now()): AgeGroup {
  const days = (now - Date.parse(iso)) / DAY;
  if (days < 7) return "This week";
  if (days < 30) return "Earlier this month";
  return "Older";
}

export function groupReleases(rows: Release[], now: number = Date.now()): { group: AgeGroup; rows: Release[] }[] {
  const out: { group: AgeGroup; rows: Release[] }[] = [];
  for (const row of rows) {
    const group = ageGroup(row.releasedAt, now);
    const last = out[out.length - 1];
    if (last && last.group === group) last.rows.push(row);
    else out.push({ group, rows: [row] });
  }
  return out;
}

/** What a release is good at, for a one-line summary. */
export function kindLabel(kind: string): string {
  switch (kind) {
    case "coding":
      return "coding";
    case "reasoning":
      return "reasoning";
    case "vision":
      return "reads images";
    case "small":
      return "small";
    default:
      return kind;
  }
}

export function seenAt(): number {
  try {
    const raw = localStorage.getItem(SEEN_KEY);
    return raw ? Number(raw) || 0 : 0;
  } catch {
    return 0;
  }
}

export function markSeen(now: number = Date.now()) {
  try {
    localStorage.setItem(SEEN_KEY, String(now));
  } catch {
    /* private mode */
  }
}

/** Releases newer than the last visit. Everything counts as seen on a first run, so it does not shout 40 at once. */
export function unseenCount(rows: Release[], since: number): number {
  if (!since) return 0;
  return rows.filter((r) => Date.parse(r.releasedAt) > since).length;
}

/** Fired on window when the ticker setting changes. */
export const TICKER_EVENT = "openharness:release-ticker";

export function setTickerEnabled(on: boolean) {
  try {
    localStorage.setItem(TICKER_KEY, on ? "on" : "off");
  } catch {
    /* private mode */
  }
  window.dispatchEvent(new Event(TICKER_EVENT));
}

export function tickerEnabled(): boolean {
  try {
    return localStorage.getItem(TICKER_KEY) !== "off";
  } catch {
    return true;
  }
}

// One feed for the whole app: Home and Models read the same answer.
interface FeedState {
  feed: ReleaseFeed | null;
  error: string | null;
  loading: boolean;
}

let state: FeedState = { feed: null, error: null, loading: false };
let lastLoad = 0;
const listeners = new Set<() => void>();

function set(next: Partial<FeedState>) {
  state = { ...state, ...next };
  for (const l of listeners) l();
}

export function refreshReleases(force = false): Promise<void> {
  if (state.loading) return Promise.resolve();
  if (!force && state.feed && Date.now() - lastLoad < REFRESH_MS) return Promise.resolve();
  set({ loading: true });
  lastLoad = Date.now();
  return api
    .modelReleases()
    .then((feed) => set({ feed, error: null, loading: false }))
    .catch((e: unknown) => set({ error: String(e), loading: false }));
}

/** For previews and tests. */
export function primeReleases(feed: ReleaseFeed | null) {
  lastLoad = feed ? Date.now() : 0;
  set({ feed, error: null, loading: false });
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The shared release feed. Loads on first use and again every 6 hours while the app is open. */
export function useReleases(enabled = true): FeedState {
  const snapshot = useSyncExternalStore(subscribe, () => state);
  useEffect(() => {
    if (!enabled) return;
    void refreshReleases();
    const timer = window.setInterval(() => void refreshReleases(), REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [enabled]);
  return snapshot;
}
