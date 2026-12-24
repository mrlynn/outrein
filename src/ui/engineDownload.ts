/**
 * The built-in engine's one download, shared by every screen. The engine
 * fetches one model at a time and keeps going when the screen that asked goes
 * away, so its progress lives here rather than in a component.
 */
import { useSyncExternalStore } from "react";
import { api, type EngineDownloadEvent, type GgufRequest, type LlamaModel, type LlamaStatus } from "../api";

export interface EngineDownload {
  request: GgufRequest;
  /** What to call it on screen, e.g. "Qwen3 8B". */
  label: string;
  /** "starting": the files are in place and the engine is picking them up. */
  phase: "downloading" | "starting";
  done: number;
  total: number;
  bytesPerSec: number;
}

/** How the last download ended. It stays until the person deals with it, so it never just disappears. */
export type DownloadEnd =
  | { state: "ready"; label: string; /** The engine's name for it. */ name: string }
  | {
      /** Stopped by the person, cut short by quitting, or failed; what came down is kept. */
      state: "unfinished";
      label: string;
      request: GgufRequest;
      done: number;
      total: number;
      /** Why, when it wasn't the person's choice. */
      error: string | null;
    };

type Fetch = (request: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) => Promise<string>;

/** The download that hasn't landed yet, kept across launches so it can be picked up again. */
const UNFINISHED_KEY = "outrein.unfinishedDownload";

type Unfinished = Pick<EngineDownload, "request" | "label" | "done" | "total">;

function remember(d: Unfinished | null) {
  try {
    if (!d) localStorage.removeItem(UNFINISHED_KEY);
    else localStorage.setItem(UNFINISHED_KEY, JSON.stringify({ request: d.request, label: d.label, done: d.done, total: d.total }));
  } catch {
    // Without storage it is only forgotten at the next launch.
  }
}

/** What the last launch left half done. */
function recall(): DownloadEnd | null {
  try {
    const d = JSON.parse(localStorage.getItem(UNFINISHED_KEY) ?? "null") as Unfinished | null;
    if (!d || typeof d.label !== "string" || typeof d.request?.name !== "string" || !Array.isArray(d.request.files)) return null;
    return { state: "unfinished", label: d.label, request: d.request, done: Number(d.done) || 0, total: Number(d.total) || 0, error: null };
  } catch {
    return null;
  }
}

let current: EngineDownload | null = null;
let ended: DownloadEnd | null = recall();
let inflight: Promise<string> | null = null;
const listeners = new Set<() => void>();
const finished = new Set<(name: string, label: string) => void>();

function sameRequest(a: GgufRequest, b: GgufRequest) {
  return a.name === b.name && a.repo === b.repo && a.files.join("\0") === b.files.join("\0");
}

function set(next: EngineDownload | null, end: DownloadEnd | null = null) {
  current = next;
  ended = end;
  listeners.forEach((l) => l());
}

export const engineDownload = {
  get: () => current,
  ended: () => ended,
  /** Puts away the note about the last download. Its files stay, so a later try still resumes. */
  dismiss() {
    if (!ended) return;
    remember(null);
    set(current);
  },
  /** Puts the note away if it is about this model, which was deleted. */
  forget(name: string) {
    if (ended && (ended.state === "ready" ? ended.name : ended.request.name) === name) engineDownload.dismiss();
  },
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
  /** Called with the engine's name for each model that lands. */
  onFinish(listener: (name: string, label: string) => void) {
    finished.add(listener);
    return () => {
      finished.delete(listener);
    };
  },
  /** Clears the in-memory download. Tests use this between cases. */
  reset() {
    inflight = null;
    remember(null);
    set(null);
  },
};

/** The download under way, or null. */
export function useEngineDownload(): EngineDownload | null {
  return useSyncExternalStore(engineDownload.subscribe, engineDownload.get);
}

/** How the last download ended, until it is dismissed or another starts. */
export function useDownloadEnd(): DownloadEnd | null {
  return useSyncExternalStore(engineDownload.subscribe, engineDownload.ended);
}

/** Downloads a model and resolves to the engine's name for it. Rejects when stopped, or when another is under way. */
export async function startEngineDownload(
  request: GgufRequest & { sizeBytes?: number },
  label: string,
  fetch: Fetch = api.engineDownload,
): Promise<string> {
  const { name: id, repo, files, forModel, sizeBytes = 0 } = request;
  const wanted: GgufRequest = { name: id, repo, files, ...(forModel ? { forModel } : {}) };
  if (current) {
    if (inflight && sameRequest(current.request, wanted)) return inflight;
    throw new Error(`${current.label} is still downloading. Wait for it, or stop it first.`);
  }
  set({ request: wanted, label, phase: "downloading", done: 0, total: sizeBytes, bytesPerSec: 0 });
  remember(current);
  let saved = 0;
  inflight = (async () => {
    try {
      const name = await fetch(wanted, (e) => {
        if (!current) return;
        if (e.event === "progress") {
          const { done, total, bytesPerSec } = e.data;
          set({ ...current, phase: done >= total ? "starting" : "downloading", done, total, bytesPerSec });
          // Now and then is enough: the files on disk know the exact number.
          if (Date.now() - saved > 5000) {
            saved = Date.now();
            remember(current);
          }
        }
      });
      remember(null);
      set(null, { state: "ready", label, name });
      finished.forEach((l) => l(name, label));
      return name;
    } catch (e) {
      const { done, total } = current ?? { done: 0, total: sizeBytes };
      remember({ request: wanted, label, done, total });
      const why = e instanceof Error ? e.message : String(e);
      set(null, { state: "unfinished", label, request: wanted, done, total, error: why.startsWith("Download stopped") ? null : why });
      throw e;
    } finally {
      inflight = null;
    }
  })();
  return inflight;
}

/** Fetches the lookup table a model was published without. */
export function startTableDownload(model: LlamaModel, fetch?: Fetch): Promise<string> {
  const table = model.missingTable;
  if (!table?.request) return Promise.reject(new Error(`Outrein doesn't know where to get the part ${model.name} is missing.`));
  return startEngineDownload({ ...table.request, sizeBytes: table.sizeBytes ?? 0 }, `the lookup table for ${model.name}`, fetch);
}

/** Downloads a model, then the lookup table it was published without, if any. */
export async function startWholeModel(
  request: GgufRequest & { sizeBytes?: number },
  label: string,
  io: { fetch?: Fetch; status?: () => Promise<Pick<LlamaStatus, "models">> } = {},
): Promise<void> {
  const name = await startEngineDownload(request, label, io.fetch);
  const { models } = await (io.status ?? api.engineStatus)();
  const model = models.find((m) => m.name === name);
  if (model?.missingTable?.request) await startTableDownload(model, io.fetch);
}

/** Carries on with a download that didn't finish. How it goes shows in the store, so this never rejects. */
export async function resumeEngineDownload(fetch?: Fetch): Promise<void> {
  if (current || ended?.state !== "unfinished") return;
  const { request, label, total } = ended;
  const wanted = { ...request, sizeBytes: total };
  await (request.forModel ? startEngineDownload(wanted, label, fetch) : startWholeModel(wanted, label, { fetch })).catch(() => {});
}

/** Resolves once no download is under way, however the last one ended. */
export async function downloadSettled(): Promise<void> {
  await inflight?.catch(() => {});
}

/** Stops it. What came down is kept, so starting again resumes. */
export const stopEngineDownload = () => api.engineCancelDownload();

/** "about 4 min", from the speed so far; null until there is one. */
export function timeLeft(d: Pick<EngineDownload, "done" | "total" | "bytesPerSec">): string | null {
  if (d.bytesPerSec <= 0 || d.total <= d.done) return null;
  const secs = (d.total - d.done) / d.bytesPerSec;
  if (secs < 60) return "under a minute";
  const min = Math.round(secs / 60);
  return min < 60 ? `about ${min} min` : `about ${Math.floor(min / 60)} h ${min % 60} min`;
}
