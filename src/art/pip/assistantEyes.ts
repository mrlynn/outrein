import type { PipEye } from "./pipEyes";
import { PIP_FRAME } from "./pipEyes";

/** Same 4×4 sheet geometry as Pip: `scenes.png` is 1254×1254. */
export const ASSISTANT_FRAME = PIP_FRAME;

export type AssistantLook = "reader" | "lens" | "glasses" | "garden";
export type AssistantScene = "journal" | "lab" | "search" | "memory";

export interface AssistantEyeSet {
  look: AssistantLook;
  scene: AssistantScene;
  /** First drawing of the scene pair. The rig holds this frame. */
  frame: 0;
  eyes: readonly PipEye[];
  /** Both eyes are drawn on frame 0 of every assistant look. */
  visible: "both";
}

/**
 * Measured from `scenes.png` frame 0 of each assistant drawing.
 * Centres are dark-bead centroids; radii cover the etched rim.
 * Frame 1 of several scenes closes or lowers the eyes, so the rig holds frame 0.
 *
 * reader/journal: both eyes open above the book.
 * lens/lab: both eyes open; the far eye sits above the magnifying glass.
 * glasses/search: both eyes open above the binoculars.
 * garden/memory: both eyes open above the watering can.
 */
export const ASSISTANT_EYES: Record<AssistantLook, AssistantEyeSet> = {
  reader: {
    look: "reader",
    scene: "journal",
    frame: 0,
    visible: "both",
    eyes: [
      { cx: 176.0, cy: 106.8, rx: 13.8, ry: 11.2, pupil: 11.8 },
      { cx: 222.1, cy: 90.9, rx: 7.7, ry: 9.3, pupil: 6.6 },
    ],
  },
  lens: {
    look: "lens",
    scene: "lab",
    frame: 0,
    visible: "both",
    eyes: [
      { cx: 141.5, cy: 111.2, rx: 13.4, ry: 11.0, pupil: 11.4 },
      { cx: 186.9, cy: 99.7, rx: 8.0, ry: 9.2, pupil: 6.8 },
    ],
  },
  glasses: {
    look: "glasses",
    scene: "search",
    frame: 0,
    visible: "both",
    eyes: [
      { cx: 148.5, cy: 110.0, rx: 12.8, ry: 10.8, pupil: 11.0 },
      { cx: 191.0, cy: 95.4, rx: 7.6, ry: 8.8, pupil: 6.5 },
    ],
  },
  garden: {
    look: "garden",
    scene: "memory",
    frame: 0,
    visible: "both",
    eyes: [
      { cx: 149.9, cy: 114.3, rx: 13.2, ry: 10.8, pupil: 11.2 },
      { cx: 192.4, cy: 107.4, rx: 7.2, ry: 8.0, pupil: 6.2 },
    ],
  },
};

export const ASSISTANT_LOOK_LIST = Object.keys(ASSISTANT_EYES) as AssistantLook[];

export function assistantEyes(look: string | null | undefined): AssistantEyeSet | undefined {
  if (!look) return undefined;
  return ASSISTANT_EYES[look as AssistantLook];
}
