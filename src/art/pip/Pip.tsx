import { createContext, useContext, useEffect, useRef, useState } from "react";
import { useLowPower } from "../plates";
import { PipRig } from "./PipRig";
import { pipEnv, subscribePipEnv } from "./pipEnv";
import { rigAllowed } from "./pipRigMath";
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
  /** Stable blink seed. Defaults to `pip`. */
  id?: string;
  /** Dev-only eye guides. Also enabled by `?calibrate=1`. */
  calibrate?: boolean;
  /** Leave empty when adjacent text already describes the activity. */
  label?: string;
}

function usePipEnv() {
  const [env, setEnv] = useState(pipEnv);
  useEffect(() => subscribePipEnv(() => setEnv(pipEnv())), []);
  return env;
}

export function Pip({ state = "idle", size = 32, still, label, preview, id = "pip", calibrate: calibrateProp }: PipProps) {
  const prefs = useContext(PipPreferences);
  const lowPower = useLowPower();
  const env = usePipEnv();
  const host = useRef<HTMLSpanElement>(null);
  const [node, setNode] = useState<HTMLSpanElement | null>(null);
  const style = preview ?? prefs.style;
  const illustrated = size >= 24 && style !== "pixel";
  const live = rigAllowed({
    illustrated,
    size,
    still: !!still,
    paused: prefs.paused,
    style,
    reducedMotion: env.reducedMotion,
    lowPower,
    documentHidden: env.hidden,
    windowBlurred: env.quiet && !env.hidden,
  });
  useEffect(() => { setNode(host.current); }, [live, state, size]);
  if (style === "hidden") return label ? <span role="status" style={{ fontSize: 12 }}>{label}</span> : null;
  const calibrate = live && (
    !!calibrateProp
    || (typeof window !== "undefined" && new URLSearchParams(window.location.search).get("calibrate") === "1")
  );
  return (
    <span
      key={state}
      ref={host}
      className={`pip ${illustrated ? "engraved" : "pip"}-${state}${live ? " pip-rigged" : ""}`}
      style={{ width: size, height: size }}
      data-still={still || prefs.paused || style === "still" || undefined}
      data-pip-id={live ? id : undefined}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={!label}
    >
      {live && node && <PipRig host={node} seedId={id} size={size} calibrate={!!calibrate} />}
    </span>
  );
}
