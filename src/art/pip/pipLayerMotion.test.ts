import { describe, expect, it } from "vitest";
import {
  layeredRigFor,
  pipRigEyesLive,
  moodPartTargets,
  nextWingRuffle,
  wingRuffleAllowed,
  wingRuffleAngle,
  fillOpacity,
} from "./pipLayerMotion";
import { rigAllowed } from "./pipRigMath";
import type { PipMood } from "./pipMoods";

const MOODS: PipMood[] = ["idle", "listening", "thinking", "working", "done", "error", "dreaming", "waking", "curious"];

describe("layered rig thresholds", () => {
  it("uses layers from 64px, the eye rig from 40px, and stays still under 40px", () => {
    expect(layeredRigFor(64, true)).toBe(true);
    expect(layeredRigFor(80, true)).toBe(true);
    expect(layeredRigFor(63, true)).toBe(false);
    expect(layeredRigFor(48, true)).toBe(false);
    expect(layeredRigFor(80, false)).toBe(false);
    const base = {
      illustrated: true,
      size: 48,
      still: false,
      paused: false,
      style: "illustrated",
      reducedMotion: false,
      lowPower: false,
      documentHidden: false,
      windowBlurred: false,
    };
    expect(rigAllowed(base)).toBe(true);
    expect(rigAllowed({ ...base, size: 39 })).toBe(false);
  });

  it("hides living eyes once a cheer or startle sprite takes over", () => {
    expect(pipRigEyesLive(true, true, false)).toBe(true);
    expect(pipRigEyesLive(false, true, false)).toBe(true);
    expect(pipRigEyesLive(false, false, true)).toBe(true);
    expect(pipRigEyesLive(false, false, false)).toBe(false);
  });
});

describe("mood part targets", () => {
  it("maps thinking, working, listening and error onto the head", () => {
    const thinking = moodPartTargets("thinking", 0.8);
    const working = moodPartTargets("working", 0.8);
    const listening = moodPartTargets("listening", 0.2);
    const error = moodPartTargets("error", 0);
    const idle = moodPartTargets("idle", 1);
    expect(thinking.headTurn).toBeLessThan(0);
    expect(thinking.headTilt).toBeGreaterThan(0);
    expect(Math.abs(working.headTurn)).toBeLessThan(Math.abs(idle.headTurn) + 0.01);
    expect(working.headTurn).toBeGreaterThan(0);
    expect(listening.headTilt).toBeGreaterThan(1);
    expect(error.headTurn).toBeLessThan(-1.5);
    expect(error.easeMs).toBeLessThan(thinking.easeMs);
    for (const mood of MOODS) {
      const part = moodPartTargets(mood, 1);
      expect(Math.abs(part.headTurn)).toBeLessThanOrEqual(2.2);
      expect(Math.abs(part.headTilt)).toBeLessThanOrEqual(2);
      expect(part.easeMs).toBeGreaterThanOrEqual(180);
      expect(part.easeMs).toBeLessThanOrEqual(300);
    }
  });
});

describe("wing ruffle", () => {
  it("never fires while listening, and waits 20 to 40 seconds at idle", () => {
    expect(wingRuffleAllowed("idle")).toBe(true);
    expect(wingRuffleAllowed("curious")).toBe(true);
    expect(wingRuffleAllowed("listening")).toBe(false);
    for (const mood of MOODS) {
      if (mood !== "idle" && mood !== "curious") expect(wingRuffleAllowed(mood)).toBe(false);
    }
    const waits = [0, 1, 2, 3, 4, 5].map((step) => nextWingRuffle("pip", step));
    expect(waits).toEqual([0, 1, 2, 3, 4, 5].map((step) => nextWingRuffle("pip", step)));
    for (const wait of waits) {
      expect(wait).toBeGreaterThanOrEqual(20_000);
      expect(wait).toBeLessThanOrEqual(40_000);
    }
    expect(wingRuffleAngle(0)).toBe(0);
    expect(wingRuffleAngle(280)).toBeGreaterThan(1);
    expect(wingRuffleAngle(720)).toBe(0);
  });
});

describe("hidden fills", () => {
  it("stay off until a part has moved far enough to uncover them", () => {
    expect(fillOpacity(0, 0.28)).toBe(0);
    expect(fillOpacity(0.04, 0.28)).toBeLessThan(0.2);
    expect(fillOpacity(0.28, 0.28)).toBe(1);
  });
});
