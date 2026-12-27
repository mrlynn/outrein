import { useContext, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { Profile } from "../api";
import { useLowPower } from "./plates";
import { Pip, PipPreferences, usePipEnv, type PipState } from "./pip/Pip";
import { PipInk } from "./pip/PipInk";
import { PipRig } from "./pip/PipRig";
import { assistantEyes } from "./pip/assistantEyes";
import { rigAllowed } from "./pip/pipRigMath";
import { useAssistantMood } from "./pip/usePipMood";
import { PipScene, type Scene } from "./PipScene";
import "./assistants.css";

type Ink = "blue" | "plum" | "russet" | "moss";

/** The birds an assistant can be: a drawing we have, in an ink of its own. */
export const LOOKS: Record<string, { label: string; scene: Scene; ink: Ink }> = {
  reader: { label: "Bird with a book", scene: "journal", ink: "blue" },
  lens: { label: "Bird with a magnifying glass", scene: "lab", ink: "plum" },
  glasses: { label: "Bird with binoculars", scene: "search", ink: "russet" },
  garden: { label: "Bird with a watering can", scene: "memory", ink: "moss" },
};

type Drawn = Pick<Profile, "name" | "icon" | "look"> & { id?: string };
const lookOf = (who: Drawn | null | undefined) => (who?.look ? LOOKS[who.look] : undefined);
const inked = (ink: Ink) => ({ "--pip-filter": `url("#pip-ink-${ink}")` }) as CSSProperties;

/** One ink filter for each look. Mounted once, beside Pip's own. */
export function AssistantInks() {
  return (
    <>
      {(["blue", "plum", "russet", "moss"] as const).map((ink) => (
        <PipInk key={ink} id={`pip-ink-${ink}`} className={`pip-tint pip-ink-${ink}`} />
      ))}
    </>
  );
}

/** Prints every Pip inside in the assistant's ink, so its working and finished poses match it. */
export function AssistantInk({ who, children }: { who?: Drawn | null; children: ReactNode }) {
  const look = lookOf(who);
  return <div style={{ display: "contents", ...(look && inked(look.ink)) }}>{children}</div>;
}

/** An assistant's picture: its bird, its emoji, or Pip for no assistant. Always beside its name, so it has no label. */
export function AssistantBird({
  who,
  size = 32,
  mood: moodProp,
  calibrate: calibrateProp,
}: {
  who: Drawn | null;
  size?: number;
  mood?: PipState;
  calibrate?: boolean;
}) {
  const prefs = useContext(PipPreferences);
  const lowPower = useLowPower();
  const env = usePipEnv();
  const host = useRef<HTMLSpanElement>(null);
  const [node, setNode] = useState<HTMLSpanElement | null>(null);
  const followed = useAssistantMood(who?.id);
  const look = lookOf(who);
  const eyes = who?.look ? assistantEyes(who.look) : undefined;
  // The pixel sheet has one bird, so there and with Pip hidden an initial tells them apart.
  const drawn = !!(who && look && prefs.style !== "pixel" && prefs.style !== "hidden");
  const live = drawn && !!eyes && rigAllowed({
    illustrated: true,
    size,
    still: false,
    paused: prefs.paused,
    style: prefs.style,
    reducedMotion: env.reducedMotion,
    lowPower,
    documentHidden: env.hidden,
    windowBlurred: env.quiet && !env.hidden,
  });
  const mood = moodProp ?? followed;
  const seed = `assistant:${who?.id ?? who?.name ?? "none"}:${who?.look ?? "none"}`;
  useEffect(() => { setNode(host.current); }, [live, size, who?.look, mood]);
  if (!who) return <Pip size={size} still={size < 80} />;
  const calibrate = live && (
    !!calibrateProp
    || (typeof window !== "undefined" && new URLSearchParams(window.location.search).get("calibrate") === "1")
  );
  return (
    <span
      aria-hidden
      data-testid="assistant-bird"
      data-look={drawn ? who.look : undefined}
      data-assistant-id={who.id}
      data-pip-mood={live ? mood : undefined}
      style={{
        width: size,
        height: size,
        flex: "none",
        display: "inline-grid",
        placeItems: "center",
        lineHeight: 1,
        fontSize: Math.round(size * 0.66),
        ...(look && inked(look.ink)),
      }}
    >
      {drawn && look ? (
        <PipScene scene={look.scene} size={size} live={live} hostRef={host}>
          {live && node && eyes && (
            <PipRig host={node} seedId={seed} size={size} mood={mood} calibrate={!!calibrate} eyes={eyes.eyes} />
          )}
        </PipScene>
      ) : look ? <b style={{ fontWeight: 600 }}>{who.name.slice(0, 1).toUpperCase()}</b> : who.icon || "🤖"}
    </span>
  );
}
