import { createContext, useContext, useEffect, useRef, useState } from "react";
import { useLowPower } from "../plates";
import { PipRig } from "./PipRig";
import { pipEnv, subscribePipEnv } from "./pipEnv";
import { PIP_DONE_SQUINT_MS, PIP_ERROR_WIDE_MS, moodHoldsFrame } from "./pipMoods";
import { layeredRigFor } from "./pipLayerMotion";
import { rigAllowed } from "./pipRigMath";
import "./pip.css";
import "./engraved.css";

export type PipState =
  | "idle" | "listening" | "thinking" | "working"
  | "done" | "error" | "dreaming" | "waking" | "curious";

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

export function usePipEnv() {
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
  const introMs = state === "done" ? PIP_DONE_SQUINT_MS : state === "error" ? PIP_ERROR_WIDE_MS : 0;
  const [handedOff, setHandedOff] = useState(false);
  useEffect(() => {
    setHandedOff(false);
    if (!live || introMs === 0) return;
    const timer = window.setTimeout(() => setHandedOff(true), introMs);
    return () => window.clearTimeout(timer);
  }, [live, introMs, state]);
  const intro = live && introMs > 0 && !handedOff;
  const hold = live && (intro || (moodHoldsFrame(state) && state !== "done" && state !== "error") || state === "waking");
  const shown: PipState = intro || (live && state === "waking") ? "idle" : state;
  const mood = state;
  // The one whole drawing stands in until every layer has loaded, and for good if one can't.
  const [plates, setPlates] = useState<"loading" | "ready" | "lost">("loading");
  const layered = plates !== "lost" && layeredRigFor(size, live) && (hold || shown === "idle");
  useEffect(() => { setNode(host.current); }, [live, state, size, shown, layered]);
  // The next layered bird is a new one, with pictures of its own to load.
  useEffect(() => { if (!layered) setPlates((p) => (p === "ready" ? "loading" : p)); }, [layered]);
  if (style === "hidden") return label ? <span role="status" style={{ fontSize: 12 }}>{label}</span> : null;
  const calibrate = live && (
    !!calibrateProp
    || (typeof window !== "undefined" && new URLSearchParams(window.location.search).get("calibrate") === "1")
  );
  const oneShot = shown === "done" || shown === "error" || shown === "waking";
  return (
    <span
      key={oneShot ? `${shown}-sprite` : "mood"}
      ref={host}
      className={`pip ${illustrated ? "engraved" : "pip"}-${shown}${live ? " pip-rigged" : ""}${layered ? " pip-layered" : ""}`}
      style={{ width: size, height: size }}
      data-still={still || prefs.paused || style === "still" || undefined}
      data-pip-id={live ? id : undefined}
      data-pip-mood={live ? mood : undefined}
      data-pip-hold={hold || undefined}
      data-pip-next={(layered && intro) || undefined}
      data-pip-loading={(layered && plates === "loading") || undefined}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={!label}
    >
      {live && node && <PipRig host={node} seedId={id} size={size} mood={mood} calibrate={!!calibrate} layered={layered} onPlates={(ready) => setPlates(ready ? "ready" : "lost")} />}
    </span>
  );
}
