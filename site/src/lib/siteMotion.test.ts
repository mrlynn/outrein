import { describe, expect, it } from "vitest";
import {
  featherDropAllowed,
  idleMotionAllowed,
  inkRevealMs,
  pointerFollowAllowed,
  quillDrawMs,
  type MotionEnv,
} from "./siteMotion";

const live: MotionEnv = { reducedMotion: false, hidden: false, inView: true, coarsePointer: false };

describe("site motion gates", () => {
  it("holds every motion still when Reduce Motion is on", () => {
    const env = { ...live, reducedMotion: true };
    expect(idleMotionAllowed(env)).toBe(false);
    expect(pointerFollowAllowed(env)).toBe(false);
    expect(featherDropAllowed(env)).toBe(false);
    expect(inkRevealMs(true)).toBe(0);
    expect(quillDrawMs(true)).toBe(0);
  });

  it("pauses offscreen and in a hidden tab", () => {
    expect(idleMotionAllowed({ ...live, inView: false })).toBe(false);
    expect(idleMotionAllowed({ ...live, hidden: true })).toBe(false);
    expect(featherDropAllowed({ ...live, inView: false })).toBe(false);
  });

  it("keeps idle motion on touch, and turns pointer follow off", () => {
    const touch = { ...live, coarsePointer: true };
    expect(idleMotionAllowed(touch)).toBe(true);
    expect(pointerFollowAllowed(touch)).toBe(false);
    expect(featherDropAllowed(touch)).toBe(true);
  });

  it("lets a fine pointer follow, and inks in between 400 and 700 ms", () => {
    expect(pointerFollowAllowed(live)).toBe(true);
    expect(inkRevealMs(false)).toBeGreaterThanOrEqual(400);
    expect(inkRevealMs(false)).toBeLessThanOrEqual(700);
    expect(quillDrawMs(false)).toBeGreaterThanOrEqual(400);
    expect(quillDrawMs(false)).toBeLessThanOrEqual(700);
  });
});
