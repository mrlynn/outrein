import { createContext, useContext } from "react";
import "./pip.css";
import "./engraved.css";

export type PipState =
  | "idle" | "listening" | "thinking" | "working"
  | "done" | "error" | "dreaming" | "waking";

export type PipStyle = "illustrated" | "pixel" | "still" | "hidden";
interface Preferences { style: PipStyle; interval: number }
export const PipPreferences = createContext<Preferences & {
  paused: boolean;
  update: (change: Partial<Preferences>) => void;
}>({ style: "illustrated", interval: 30, paused: false, update: () => {} });

interface PipProps {
  preview?: "pixel" | "illustrated";
  state?: PipState;
  size?: number;
  still?: boolean;
  /** Leave empty when adjacent text already describes the activity. */
  label?: string;
}

export function Pip({ state = "idle", size = 32, still, label, preview }: PipProps) {
  const prefs = useContext(PipPreferences);
  const style = preview ?? prefs.style;
  if (style === "hidden") return label ? <span role="status" style={{ fontSize: 12 }}>{label}</span> : null;
  const illustrated = size >= 24 && style !== "pixel";
  return (
    <span
      key={state}
      className={`pip ${illustrated ? "engraved" : "pip"}-${state}`}
      style={{ width: size, height: size }}
      data-still={still || prefs.paused || style === "still" || undefined}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={!label}
    />
  );
}
