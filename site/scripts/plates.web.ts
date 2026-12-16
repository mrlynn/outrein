/**
 * The web stand-in for the app's plates.ts: the same "living plates" choice
 * (stored under the same key, so the setting reads the same), but no Low Power
 * Mode, since a browser can't ask macOS. Reduce motion is handled by Panorama.
 */
import { useEffect, useState } from "react";

export const PLATES_KEY = "outrein.plates";
export const PLATES_EVENT = "oh-plates-change";

export function platesLiving(): boolean {
  try {
    return localStorage.getItem(PLATES_KEY) !== "still";
  } catch {
    return true;
  }
}

export function setPlatesLiving(on: boolean) {
  if (on) localStorage.removeItem(PLATES_KEY);
  else localStorage.setItem(PLATES_KEY, "still");
  window.dispatchEvent(new Event(PLATES_EVENT));
}

export function usePlatesLiving(): boolean {
  const [on, setOn] = useState(true);
  useEffect(() => {
    const sync = () => setOn(platesLiving());
    sync();
    window.addEventListener(PLATES_EVENT, sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(PLATES_EVENT, sync);
      window.removeEventListener("storage", sync);
    };
  }, []);
  return on;
}

export function useLowPower(): boolean {
  return false;
}
