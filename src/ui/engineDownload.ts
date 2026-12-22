/**
 * The built-in engine's one download, shared by every screen. The engine
 * fetches one model at a time and keeps going when the screen that asked goes
 * away, so its progress lives here rather than in a component.
 */
import { useSyncExternalStore } from "react";
import { api, type EngineDownloadEvent, type GgufRequest } from "../api";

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

type Fetch = (request: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) => Promise<string>;

let current: EngineDownload | null = null;
const listeners = new Set<() => void>();
const finished = new Set<(name: string, label: string) => void>();

function set(next: EngineDownload | null) {
  current = next;
  listeners.forEach((l) => l());
}

export const engineDownload = {
  get: () => current,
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
};

/** The download under way, or null. */
export function useEngineDownload(): EngineDownload | null {
  return useSyncExternalStore(engineDownload.subscribe, engineDownload.get);
}

/** Downloads a model and resolves to the engine's name for it. Rejects when stopped, or when another is under way. */
export async function startEngineDownload(
  request: GgufRequest & { sizeBytes?: number },
  label: string,
  fetch: Fetch = api.engineDownload,
): Promise<string> {
  if (current) throw new Error(`${current.label} is still downloading. Wait for it, or stop it first.`);
  const { name: id, repo, files, sizeBytes = 0 } = request;
  const wanted = { name: id, repo, files };
  set({ request: wanted, label, phase: "downloading", done: 0, total: sizeBytes, bytesPerSec: 0 });
  let name: string;
  try {
    name = await fetch(wanted, (e) => {
      if (!current) return;
      if (e.event === "progress") {
        const { done, total, bytesPerSec } = e.data;
        set({ ...current, phase: done >= total ? "starting" : "downloading", done, total, bytesPerSec });
      }
    });
  } finally {
    set(null);
  }
  finished.forEach((l) => l(name, label));
  return name;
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
