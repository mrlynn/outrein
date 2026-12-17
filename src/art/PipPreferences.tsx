import { useEffect, useState, type ReactNode } from "react";
import { PipPreferences, type PipStyle } from "./pip/Pip";

const key = "outrein.pip";
function read() {
  try {
    const { style, interval } = JSON.parse(localStorage.getItem(key) ?? "{}");
    return {
      style: (["pixel", "still", "hidden"].includes(style) ? style : "illustrated") as PipStyle,
      interval: [15, 60].includes(interval) ? Number(interval) : 30,
    };
  } catch {
    return { style: "illustrated" as const, interval: 30 };
  }
}

export function PipProvider({ children, paused = false }: { children: ReactNode; paused?: boolean }) {
  const [prefs, setPrefs] = useState(read);
  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === key || event.key === null) setPrefs(read());
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);
  return (
    <PipPreferences.Provider value={{ ...prefs, paused, update(change) {
      const next = { ...prefs, ...change };
      setPrefs(next);
      try { localStorage.setItem(key, JSON.stringify(next)); } catch { /* Session only. */ }
    } }}>
      {children}
    </PipPreferences.Provider>
  );
}
