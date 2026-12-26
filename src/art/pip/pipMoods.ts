import type { PipState } from "./Pip";

export type PipMood = PipState;

export type PipGaze = "pointer" | "composer" | "away" | "stream" | "none";

export interface PipMoodParams {
  /** Pupil size relative to the idle bead. */
  pupil: number;
  /** Resting upper-lid close, 0 open to 1 shut. */
  lid: number;
  gaze: PipGaze;
  /** Multiplies idle blink wait. 0 holds the lids and skips blinks. */
  blink: number;
  /** Head/body tilt in degrees, around the perch. */
  tilt: number;
  /** Blink duration. Thinking uses a slower close. */
  blinkMs: number;
  /** Breathing period. Dreaming is slower. */
  breatheMs: number;
}

export const PIP_MOOD_EASE_MS = 220;
export const PIP_MOOD_DEBOUNCE_MS = 250;
export const PIP_DONE_SQUINT_MS = 600;
export const PIP_ERROR_WIDE_MS = 500;
export const PIP_CURIOUS_MS = 600;
export const PIP_SLOW_BLINK_MS = 280;
export const PIP_WAKE_BLINK_MS = 180;

/**
 * Mood on frame 0. Sprite frames still carry cheer, startle and sleep;
 * these values are the in-between life of the living eyes.
 */
export const PIP_MOODS: Record<PipMood, PipMoodParams> = {
  idle: { pupil: 1, lid: 0, gaze: "pointer", blink: 1, tilt: 0, blinkMs: 140, breatheMs: 4000 },
  listening: { pupil: 1.06, lid: 0.08, gaze: "composer", blink: 1.55, tilt: 2.8, blinkMs: 140, breatheMs: 4000 },
  thinking: { pupil: 0.94, lid: 0.32, gaze: "away", blink: 1.8, tilt: -3.2, blinkMs: PIP_SLOW_BLINK_MS, breatheMs: 4600 },
  working: { pupil: 1.02, lid: 0.1, gaze: "stream", blink: 1, tilt: 2.1, blinkMs: 140, breatheMs: 3600 },
  done: { pupil: 1.08, lid: 0.58, gaze: "none", blink: 0, tilt: 2.6, blinkMs: 140, breatheMs: 4000 },
  error: { pupil: 0.62, lid: 0, gaze: "none", blink: 0, tilt: -3.4, blinkMs: 140, breatheMs: 4000 },
  dreaming: { pupil: 1, lid: 1, gaze: "none", blink: 0, tilt: 0, blinkMs: 140, breatheMs: 5600 },
  waking: { pupil: 1, lid: 1, gaze: "none", blink: 0, tilt: 0.8, blinkMs: PIP_WAKE_BLINK_MS, breatheMs: 4800 },
  curious: { pupil: 1.18, lid: 0.02, gaze: "pointer", blink: 1.25, tilt: 3, blinkMs: 140, breatheMs: 4000 },
};

export function moodParams(mood: PipMood): PipMoodParams {
  return PIP_MOODS[mood];
}

/** Frame-0 moods the rig can play while the sprite holds the idle drawing. */
export function moodHoldsFrame(mood: PipMood): boolean {
  switch (mood) {
    case "idle":
    case "listening":
    case "thinking":
    case "working":
    case "curious":
    case "done":
    case "error":
    case "waking":
      return true;
    case "dreaming":
      return false;
    default: {
      const exhaustive: never = mood;
      return exhaustive;
    }
  }
}

export function clampTilt(deg: number): number {
  return Math.max(-4, Math.min(4, deg));
}
