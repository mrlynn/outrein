/**
 * Lands, built once per time of day and kept. A worker builds them where there
 * is one (the app); elsewhere (tests) they are built in place.
 */
import { land, timeOfDay, type Land, type TimeOfDay } from "./land";

const SEED = 23;
const built = new Map<TimeOfDay, Land>();
const pending = new Map<TimeOfDay, Promise<Land>>();
let worker: Worker | null | undefined;
let nextId = 0;
const waiting = new Map<number, (l: Land) => void>();

function getWorker(): Worker | null {
  if (worker !== undefined) return worker;
  try {
    worker = typeof Worker === "undefined" ? null : new Worker(new URL("./land.worker.ts", import.meta.url), { type: "module" });
    worker?.addEventListener("message", (e: MessageEvent<{ id: number; land: Land }>) => {
      waiting.get(e.data.id)?.(e.data.land);
      waiting.delete(e.data.id);
    });
  } catch {
    worker = null;
  }
  return worker;
}

/** The land for a time of day if it is already built. */
export function peekLand(time: TimeOfDay): Land | undefined {
  return built.get(time);
}

/** The land for a time of day, built off the main thread the first time. */
export function getLand(time: TimeOfDay): Promise<Land> {
  const have = built.get(time);
  if (have) return Promise.resolve(have);
  let p = pending.get(time);
  if (!p) {
    const w = getWorker();
    p = w
      ? new Promise<Land>((resolve) => {
          const id = nextId++;
          waiting.set(id, resolve);
          w.postMessage({ id, time, seed: SEED });
        })
      : Promise.resolve(land(time, SEED));
    p = p.then((l) => {
      built.set(time, l);
      pending.delete(time);
      return l;
    });
    pending.set(time, p);
  }
  return p;
}

/** Starts building the land for now, so it is ready by the time Home shows it. */
export function preloadLand(now = new Date()) {
  void getLand(timeOfDay(now.getHours()));
}
