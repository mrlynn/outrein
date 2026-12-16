/// <reference lib="webworker" />
/** Builds lands away from the main thread, so the home screen never waits on hatching. */
import { land, type TimeOfDay } from "./land";

self.onmessage = (e: MessageEvent<{ id: number; time: TimeOfDay; seed: number }>) => {
  const { id, time, seed } = e.data;
  (self as unknown as Worker).postMessage({ id, land: land(time, seed) });
};
