import { useEffect } from "react";

/**
 * A model's settings can be changed from the sampling menu, the tool mode menu
 * and the tuning list. Each says so here, so the others show the new value.
 */
const CHANGED = "outrein:model-settings";

export function modelSettingsChanged() {
  window.dispatchEvent(new Event(CHANGED));
}

export function useModelSettingsChanged(reload: () => void) {
  useEffect(() => {
    window.addEventListener(CHANGED, reload);
    return () => window.removeEventListener(CHANGED, reload);
  }, [reload]);
}
