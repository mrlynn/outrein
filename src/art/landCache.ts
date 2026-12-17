/**
 * Lands, built once per time of day and kept. A worker builds them where there
 * is one (the app); elsewhere (tests) they are built in place.
 */
import { land, seasonOf, timeOfDay, type Land, type Season, type TimeOfDay } from "./land";

const SEED = 23;
const built = new Map<string, Land>();
const pending = new Map<string, Promise<Land>>();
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

const keyOf = (time: TimeOfDay, season: Season) => `${time}|${season}`;

/** The land for a time of day and season if it is already built. */
export function peekLand(time: TimeOfDay, season: Season): Land | undefined {
  return built.get(keyOf(time, season));
}

/** The land for a time of day and season, built off the main thread the first time. */
export function getLand(time: TimeOfDay, season: Season): Promise<Land> {
  const key = keyOf(time, season);
  const have = built.get(key);
  if (have) return Promise.resolve(have);
  let p = pending.get(key);
  if (!p) {
    const w = getWorker();
    p = w
      ? new Promise<Land>((resolve) => {
          const id = nextId++;
          waiting.set(id, resolve);
          w.postMessage({ id, time, season, seed: SEED });
        })
      : Promise.resolve(land(time, SEED, season));
    p = p.then((l) => {
      built.set(key, l);
      pending.delete(key);
      return l;
    });
    pending.set(key, p);
  }
  return p;
}

/** Starts building the land for now, so it is ready by the time Home shows it. */
export function preloadLand(now = new Date()) {
  void getLand(timeOfDay(now.getHours()), seasonOf(now));
}
