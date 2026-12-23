import { useContext, type CSSProperties, type ReactNode } from "react";
import type { Profile } from "../api";
import { Pip, PipPreferences } from "./pip/Pip";
import { PipInk } from "./pip/PipInk";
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

type Drawn = Pick<Profile, "name" | "icon" | "look">;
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
export function AssistantBird({ who, size = 32 }: { who: Drawn | null; size?: number }) {
  const { style } = useContext(PipPreferences);
  if (!who) return <Pip size={size} still={size < 80} />;
  const look = lookOf(who);
  // The pixel sheet has one bird, so there and with Pip hidden an initial tells them apart.
  const drawn = look && style !== "pixel" && style !== "hidden";
  return (
    <span
      aria-hidden
      data-testid="assistant-bird"
      data-look={drawn ? who.look : undefined}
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
      {drawn ? <PipScene scene={look.scene} size={size} /> : look ? <b style={{ fontWeight: 600 }}>{who.name.slice(0, 1).toUpperCase()}</b> : who.icon || "🤖"}
    </span>
  );
}
