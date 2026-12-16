/**
 * Settings › General › "Bring the plates to life", and macOS Low Power Mode.
 * Either one off and the plates are still prints.
 */
import { useEffect, useState } from "react";
import { isTauri, invoke } from "@tauri-apps/api/core";

/** localStorage key: "still" when the person turned the living plates off. */
export const PLATES_KEY = "outrein.plates";
/** Fired on window when the setting changes in this window. */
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

/** The setting, kept current when it changes here or in another window. */
export function usePlatesLiving(): boolean {
  const [on, setOn] = useState(platesLiving);
  useEffect(() => {
    const sync = () => setOn(platesLiving());
    const onStorage = (e: StorageEvent) => (e.key === PLATES_KEY || e.key === null) && sync();
    window.addEventListener(PLATES_EVENT, sync);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(PLATES_EVENT, sync);
      window.removeEventListener("storage", onStorage);
    };
  }, []);
  return on;
}

/** macOS Low Power Mode, checked when the window comes back and every minute while it shows. */
export function useLowPower(): boolean {
  const [low, setLow] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    let alive = true;
    const check = () => {
      if (document.hidden) return;
      invoke<boolean>("low_power_mode")
        .then((v) => alive && setLow(v))
        .catch(() => {});
    };
    check();
    const id = window.setInterval(check, 60_000);
    document.addEventListener("visibilitychange", check);
    return () => {
      alive = false;
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", check);
    };
  }, []);
  return low;
}
