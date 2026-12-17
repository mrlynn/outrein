import { lazy, Suspense, useEffect, useState } from "react";
import { sequence } from "./game";

const Game = lazy(() => import("./FlightGame"));

export function SecretFlight() {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (open) return;
    const match = sequence();
    function listen(e: KeyboardEvent) {
      if (e.repeat) return;
      const el = e.target;
      if (!(el instanceof HTMLElement)) return;
      const blocked = e.isComposing || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey ||
        document.querySelector('[role="dialog"], [role="menu"], [role="listbox"]') ||
        el.isContentEditable || el.closest?.('input, select, [role="slider"], [role="tree"]') ||
        el instanceof HTMLTextAreaElement;
      const key = blocked ? "" : e.key === "B" || e.key === "A" ? e.key.toLowerCase() : e.key;
      if (match(key, performance.now())) {
        e.preventDefault();
        e.stopPropagation();
        setOpen(true);
      }
    }
    window.addEventListener("keydown", listen, true);
    return () => window.removeEventListener("keydown", listen, true);
  }, [open]);
  return open ? <Suspense fallback={null}><Game close={() => setOpen(false)} /></Suspense> : null;
}
