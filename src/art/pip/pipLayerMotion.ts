import type { PipMood } from "./pipMoods";
import { pipRng, pipSeed } from "./pipRigMath";

/** Illustrated Pip uses the cut layers from this size up. */
export const PIP_LAYER_MIN_SIZE = 64;
export const PIP_HEAD_TURN_MAX = 2.2;
export const PIP_HEAD_EASE_MS = 240;
export const PIP_ERROR_EASE_MS = 180;
export const PIP_WING_RUFFLE_MS = 720;
export const PIP_TAIL_FLICK_MS = 280;
export const PIP_RUFFLE_WAIT_MIN = 20_000;
export const PIP_RUFFLE_WAIT_SPAN = 20_000;

export interface PipPartTargets {
  headTurn: number;
  headTilt: number;
  easeMs: number;
}

export function layeredRigFor(size: number, live: boolean): boolean {
  return live && size >= PIP_LAYER_MIN_SIZE;
}

/**
 * Living eyes stay on the idle drawing, and on a held intro beat.
 * Cheer, startle and sleep sprites already have painted eyes.
 */
export function pipRigEyesLive(hold: boolean, layered: boolean, idleDrawing: boolean): boolean {
  return hold || layered || idleDrawing;
}

export function clampHeadTurn(deg: number): number {
  return Math.max(-PIP_HEAD_TURN_MAX, Math.min(PIP_HEAD_TURN_MAX, deg));
}

/** Horizontal look, −1 left to 1 right, from a gaze point and the bird box. */
export function lookAmount(bird: { left: number; width: number }, lookX: number | null): number {
  if (lookX == null || bird.width <= 0) return 0;
  const cx = bird.left + bird.width / 2;
  return Math.max(-1, Math.min(1, (lookX - cx) / Math.max(bird.width * 0.9, 48)));
}

/**
 * Mood targets for the cut parts. Head turn follows gaze; moods add a small
 * tilt or a pull away. Degrees stay inside a few degrees so the etching holds.
 */
export function moodPartTargets(mood: PipMood, look: number): PipPartTargets {
  const follow = clampHeadTurn(look * 1.7);
  switch (mood) {
    case "idle":
      return { headTurn: follow, headTilt: 0, easeMs: PIP_HEAD_EASE_MS };
    case "listening":
      return { headTurn: clampHeadTurn(follow * 0.7 + 0.4), headTilt: 1.5, easeMs: PIP_HEAD_EASE_MS };
    case "curious":
      return { headTurn: clampHeadTurn(look * 2.1), headTilt: 1.7, easeMs: 220 };
    case "thinking":
      return { headTurn: -1.9, headTilt: 1.5, easeMs: 260 };
    case "working":
      return { headTurn: clampHeadTurn(look * 1.15), headTilt: 0.5, easeMs: 200 };
    case "done":
      return { headTurn: 0.3, headTilt: 0.4, easeMs: PIP_HEAD_EASE_MS };
    case "error":
      return { headTurn: -2.1, headTilt: -1.2, easeMs: PIP_ERROR_EASE_MS };
    case "waking":
      return { headTurn: 0.2, headTilt: 0.3, easeMs: 280 };
    case "dreaming":
      return { headTurn: 0, headTilt: 0, easeMs: PIP_HEAD_EASE_MS };
    default: {
      const exhaustive: never = mood;
      return exhaustive;
    }
  }
}

/** Wing ruffle is an idle habit. Curious is idle with the pointer nearby. Listening holds the wing still. */
export function wingRuffleAllowed(mood: PipMood): boolean {
  switch (mood) {
    case "idle":
    case "curious":
      return true;
    case "listening":
    case "thinking":
    case "working":
    case "done":
    case "error":
    case "dreaming":
    case "waking":
      return false;
    default: {
      const exhaustive: never = mood;
      return exhaustive;
    }
  }
}

export function nextWingRuffle(id: string, step: number): number {
  const rng = pipRng(pipSeed(id) + step * 0x85ebca6b);
  return PIP_RUFFLE_WAIT_MIN + rng() * PIP_RUFFLE_WAIT_SPAN;
}

/** One ruffle: lift, settle, rest. Returns degrees. */
export function wingRuffleAngle(elapsed: number, duration = PIP_WING_RUFFLE_MS): number {
  if (elapsed <= 0 || elapsed >= duration) return 0;
  const t = elapsed / duration;
  if (t < 0.38) return 3.2 * (t / 0.38);
  if (t < 0.62) return 3.2 - 1.0 * ((t - 0.38) / 0.24);
  return 2.2 * (1 - (t - 0.62) / 0.38);
}

export function tailFlickAngle(elapsed: number, duration = PIP_TAIL_FLICK_MS): number {
  if (elapsed <= 0 || elapsed >= duration) return 0;
  const t = elapsed / duration;
  const wave = t < 0.45 ? t / 0.45 : 1 - (t - 0.45) / 0.55;
  return -3.4 * wave;
}

export function fillOpacity(amount: number, fullAt: number): number {
  if (fullAt <= 0) return 0;
  return Math.max(0, Math.min(1, Math.abs(amount) / fullAt));
}
