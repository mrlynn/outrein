import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { api } from "./api";

/**
 * Which optional parts of the interface are on. `lab` is Settings › General ›
 * Show Lab and learning: Compare, Test, Runs and Lessons under
 * Library in the sidebar, plus the token toggle and run links on replies. Turning it off
 * hides them and deletes nothing.
 */
export interface Features {
  lab: boolean;
  setLab: (on: boolean) => void;
}

// Components rendered on their own (tests, previews) see every feature.
const FeaturesContext = createContext<Features>({ lab: true, setLab: () => {} });

export function useFeatures(): Features {
  return useContext(FeaturesContext);
}

/** Loads the Lab switch from the app's settings and saves changes back. */
export function FeaturesProvider({ children }: { children: ReactNode }) {
  const [lab, setLabState] = useState(false);
  useEffect(() => {
    api.getUiLab().then(setLabState).catch(() => {});
  }, []);
  const setLab = useCallback((on: boolean) => {
    setLabState(on);
    api.setUiLab(on).catch(() => {});
  }, []);
  const value = useMemo(() => ({ lab, setLab }), [lab, setLab]);
  return <FeaturesContext.Provider value={value}>{children}</FeaturesContext.Provider>;
}

/** A fixed value, for the browser preview. */
export function StaticFeatures({ lab, children }: { lab: boolean; children: ReactNode }) {
  const [on, setOn] = useState(lab);
  const value = useMemo(() => ({ lab: on, setLab: setOn }), [on]);
  return <FeaturesContext.Provider value={value}>{children}</FeaturesContext.Provider>;
}
