import { useEffect, useSyncExternalStore } from "react";
import { api, type Release, type ReleaseFeed } from "../api";

/** When the person last opened the New releases list. Rows after it are "new". */
export const SEEN_KEY = "outrein.releasesSeenAt";
/** Set to "off" to hide the home ticker. */
export const TICKER_KEY = "outrein.releaseTicker";

const REFRESH_MS = 6 * 60 * 60 * 1000;

export type Lens = "all" | "yours" | "coding" | "vision" | "fits" | "ollama" | "too-big";

export const LENSES: { id: Lens; label: string }[] = [
  { id: "all", label: "All" },
  { id: "coding", label: "Coding" },
  { id: "vision", label: "Reads images" },
  { id: "fits", label: "Fits my memory" },
  { id: "ollama", label: "On Ollama" },
  { id: "too-big", label: "Too big for this Mac" },
];

/** Families by the words that give them away, in a model name or a publisher. */
const FAMILIES: { family: string; words: string[] }[] = [
  { family: "qwen", words: ["qwen", "qwq"] },
  { family: "llama", words: ["llama", "meta-llama"] },
  { family: "gemma", words: ["gemma"] },
  { family: "mistral", words: ["mistral", "devstral", "codestral", "ministral", "magistral", "mixtral"] },
  { family: "deepseek", words: ["deepseek"] },
  { family: "granite", words: ["granite"] },
  { family: "phi", words: ["phi-", "phi3", "phi4"] },
  { family: "glm", words: ["glm", "zai-org"] },
  { family: "kimi", words: ["kimi", "moonshot"] },
  { family: "minimax", words: ["minimax"] },
  { family: "nemotron", words: ["nemotron"] },
  { family: "olmo", words: ["olmo"] },
  { family: "smollm", words: ["smollm"] },
  { family: "lfm", words: ["lfm", "liquidai"] },
  { family: "gpt-oss", words: ["gpt-oss"] },
];

function familyOf(text: string): string | null {
  const lower = text.toLowerCase();
  return FAMILIES.find((f) => f.words.some((w) => lower.includes(w)))?.family ?? null;
}

function isCoder(text: string): boolean {
  return /coder|codestral|devstral|starcoder|(^|[-_/:])code($|[-_/:])/i.test(text);
}

/** "qwen4-coder" from `ollama::qwen4-coder:30b` or `ollama::hf.co/unsloth/Qwen4-Coder-GGUF:Q4_K_M`. */
export function shortModelName(key: string): string {
  const name = key.includes("::") ? key.slice(key.indexOf("::") + 2) : key;
  const base = name.split(":")[0];
  return base.split("/").pop()!.replace(/-gguf$/i, "");
}

/**
 * The "Like yours" lens for the model the person uses: the same family, or
 * any coding model when theirs is a coder. Null when nothing is known.
 */
export function likeYours(currentKey: string | undefined): { label: string; test: (r: Release) => boolean } | null {
  if (!currentKey) return null;
  const name = shortModelName(currentKey);
  // Read the model, not its backend: "ollama::" would otherwise read as Llama.
  const bare = currentKey.includes("::") ? currentKey.slice(currentKey.indexOf("::") + 2) : currentKey;
  const family = familyOf(bare);
  const coder = isCoder(bare);
  if (!family && !coder) return null;
  return {
    label: `Like ${name}`,
    test: (r) => (family !== null && familyOf(`${r.publisher}/${r.name}`) === family) || (coder && r.kinds.includes("coding")),
  };
}

export function inLens(release: Release, lens: Lens, currentKey?: string): boolean {
  // Models this Mac cannot hold live only under their own lens.
  if (lens === "too-big") return release.tooBig;
  if (release.tooBig) return false;
  switch (lens) {
    case "all":
      return true;
    case "yours":
      return likeYours(currentKey)?.test(release) ?? true;
    case "coding":
      return release.kinds.includes("coding");
    case "vision":
      return release.kinds.includes("vision");
    case "fits":
      return release.fit === "fits" || release.fit === "tight";
    case "ollama":
      return release.source === "ollama";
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
export const TICKER_EVENT = "outrein:release-ticker";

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

let again = false;

export function refreshReleases(force = false): Promise<void> {
  if (state.loading) {
    // A change while a check runs (such as a new watchlist) checks again after it.
    again ||= force;
    return Promise.resolve();
  }
  if (!force && state.feed && Date.now() - lastLoad < REFRESH_MS) return Promise.resolve();
  set({ loading: true });
  lastLoad = Date.now();
  return api
    .modelReleases(customWatchlist() ?? undefined)
    .then((feed) => set({ feed, error: null, loading: false }))
    .catch((e: unknown) => set({ error: String(e), loading: false }))
    .finally(() => {
      if (again) {
        again = false;
        void refreshReleases(true);
      }
    });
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

/** Set to "on" for a weekly notification about new coding models. Off by default. */
export const NOTICE_KEY = "outrein.releaseNotice";
/** When the last weekly notification went out. */
export const NOTICE_AT_KEY = "outrein.releaseNoticeAt";

const WEEK = 7 * DAY;

function readNumber(key: string): number {
  try {
    return Number(localStorage.getItem(key)) || 0;
  } catch {
    return 0;
  }
}

export function noticeEnabled(): boolean {
  try {
    return localStorage.getItem(NOTICE_KEY) === "on";
  } catch {
    return false;
  }
}

export function setNoticeEnabled(on: boolean) {
  try {
    localStorage.setItem(NOTICE_KEY, on ? "on" : "off");
  } catch {
    /* private mode */
  }
  window.dispatchEvent(new Event(TICKER_EVENT));
}

export function lastNoticeAt(): number {
  return readNumber(NOTICE_AT_KEY);
}

export function markNoticed(now: number = Date.now()) {
  try {
    localStorage.setItem(NOTICE_AT_KEY, String(now));
  } catch {
    /* private mode */
  }
}

/**
 * The weekly notification, or null when a week has not passed or nothing new
 * fits. Counts coding models, plus models like the one in use.
 */
export function weeklyNotice(
  rows: Release[],
  now: number,
  last: number,
  currentKey?: string,
): { title: string; body: string } | null {
  if (last && now - last < WEEK) return null;
  const since = Math.max(last, now - WEEK);
  const yours = likeYours(currentKey);
  const fresh = rows.filter(
    (r) => Date.parse(r.releasedAt) > since && (r.kinds.includes("coding") || !!yours?.test(r)),
  );
  if (fresh.length === 0) return null;
  const allCoding = fresh.every((r) => r.kinds.includes("coding"));
  const noun = allCoding ? "coding model" : "open model";
  const title = `${fresh.length} new ${noun}${fresh.length === 1 ? "" : "s"} this week`;
  const names = fresh.slice(0, 3).map((r) => r.name);
  const more = fresh.length > 3 ? ` and ${fresh.length - 3} more` : "";
  return { title, body: `${names.join(", ")}${more}. Open Models › New releases to try one.` };
}

/** The labs the feed follows, when the person changed the list. */
export const WATCHLIST_KEY = "outrein.releaseWatchlist";

export function customWatchlist(): string[] | null {
  try {
    const raw = localStorage.getItem(WATCHLIST_KEY);
    const list = raw ? (JSON.parse(raw) as unknown) : null;
    return Array.isArray(list) && list.every((x) => typeof x === "string") && list.length > 0 ? list : null;
  } catch {
    return null;
  }
}

/** Saves the list (null goes back to the default) and checks again. */
export function setCustomWatchlist(list: string[] | null) {
  try {
    if (list && list.length > 0) localStorage.setItem(WATCHLIST_KEY, JSON.stringify(list));
    else localStorage.removeItem(WATCHLIST_KEY);
  } catch {
    /* private mode */
  }
  void refreshReleases(true);
}

/** A Hugging Face user or org name, from a name or a profile link. Null when it cannot be one. */
export function cleanLabName(raw: string): string | null {
  const name = raw.trim().replace(/^https?:\/\/huggingface\.co\//i, "").replace(/\/+$/, "").split("/")[0];
  return /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name) ? name : null;
}
