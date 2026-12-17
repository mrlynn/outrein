import { useContext, useState, type CSSProperties } from "react";
import { Pip, PipPreferences, type PipState } from "./pip/Pip";
import "./pipScene.css";

// Each illustration occupies two neighboring cells of the 4×4 sheet.
export const scenes = {
  journal: "thinking", memory: "working", project: "working", lab: "thinking",
  subagents: "listening", search: "listening", empty: "idle", settings: "idle",
} satisfies Record<string, PipState>;
export type Scene = keyof typeof scenes;

export function PipScene({ scene, size = 64, preview = false, active = false }: {
  scene: Scene; size?: number; preview?: boolean; active?: boolean;
}) {
  const { style, paused } = useContext(PipPreferences);
  const [finished, setFinished] = useState(false);
  if (!preview && style === "hidden") return null;
  if (!preview && style === "pixel") return <Pip state={active ? "working" : scenes[scene]} size={size} still={!active} />;
  const index = Object.keys(scenes).indexOf(scene);
  const x = (index % 2) * 2;
  return (
    <span aria-hidden className="pip pip-scene" data-scene={scene} data-active={active || undefined}
      onAnimationEnd={() => setFinished(true)}
      onPointerEnter={() => setFinished(false)}
      data-still={finished || paused || (!preview && style === "still") || undefined}
      style={{
        width: size, height: size,
        "--first": (x * 100 / 3) + "%",
        "--second": ((x + 1) * 100 / 3) + "%",
        backgroundPositionY: (Math.floor(index / 2) * 100 / 3) + "%",
      } as CSSProperties}
    />
  );
}

export type ChatPose = PipState | Scene;

/** The status line and conversation footer share one pose at a time. */
export function ChatPip({ pose }: { pose: ChatPose }) {
  return pose in scenes
    ? <PipScene key={pose} scene={pose as Scene} size={40} active />
    : <Pip state={pose as PipState} size={32} still={pose === "idle"} />;
}
