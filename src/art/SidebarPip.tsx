import { useContext, useEffect, useState } from "react";
import { Pip, PipPreferences } from "./pip/Pip";

const gestures = ["preen", "hop", "stretch"] as const;
type Gesture = typeof gestures[number] | "sleep";

/** Ambient gestures never change the agent's real status. */
export function SidebarPip() {
  const { style, interval, paused } = useContext(PipPreferences);
  const [gesture, setGesture] = useState<Gesture | null>(null);
  // Hover and motion preferences can interrupt CSS without an animationend event.
  useEffect(() => {
    if (!gesture || gesture === "sleep") return;
    const reset = window.setTimeout(() => setGesture(null), 1700);
    return () => window.clearTimeout(reset);
  }, [gesture]);

  useEffect(() => {
    setGesture(null);
    if (style !== "illustrated" || paused) return;
    let next = 0;
    let lastInput = Date.now();
    let timer: number;
    let asleep = false;
    const schedule = () => {
      timer = window.setTimeout(() => {
        if (Date.now() - lastInput >= 120_000) {
          asleep = true;
          setGesture("sleep");
          return;
        }
        setGesture(gestures[next++ % gestures.length]);
        schedule();
      }, interval * 1000);
    };
    const active = () => {
      lastInput = Date.now();
      if (asleep) {
        asleep = false;
        setGesture(null);
        schedule();
      }
    };
    const events = ["pointermove", "pointerdown", "keydown", "wheel", "focus"];
    events.forEach(event => window.addEventListener(event, active, { passive: true }));
    schedule();
    return () => {
      window.clearTimeout(timer);
      events.forEach(event => window.removeEventListener(event, active));
    };
  }, [style, interval, paused]);

  if (style === "hidden") return null;

  return (
    <span className="pip-brand" data-tauri-drag-region data-gesture={gesture ?? undefined}>
      <Pip size={50} />
    </span>
  );
}
