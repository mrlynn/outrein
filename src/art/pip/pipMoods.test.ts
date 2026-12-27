import { describe, expect, it } from "vitest";
import { PIP_MOODS, clampTilt, moodHoldsFrame, moodParams } from "./pipMoods";
import type { PipState } from "./Pip";

const STATES: PipState[] = ["idle", "listening", "thinking", "working", "done", "error", "dreaming", "waking", "curious"];

describe("mood parameter table", () => {
  it("covers every Pip state with subtle lids, pupils, gaze, blinks and tilt", () => {
    expect(Object.keys(PIP_MOODS).sort()).toEqual([...STATES].sort());
    for (const state of STATES) {
      const mood = moodParams(state);
      expect(mood.pupil).toBeGreaterThan(0.6);
      expect(mood.pupil).toBeLessThan(1.25);
      expect(mood.lid).toBeGreaterThanOrEqual(0);
      expect(mood.lid).toBeLessThanOrEqual(1);
      expect(Math.abs(mood.tilt)).toBeLessThanOrEqual(4);
    }
  });

  it("gives listening, thinking, working, done, error, sleep and curious distinct faces", () => {
    expect(PIP_MOODS.idle.gaze).toBe("pointer");
    expect(PIP_MOODS.listening.gaze).toBe("composer");
    expect(PIP_MOODS.listening.blink).toBeGreaterThan(PIP_MOODS.idle.blink);
    expect(PIP_MOODS.thinking.gaze).toBe("away");
    expect(PIP_MOODS.thinking.lid).toBeGreaterThan(PIP_MOODS.idle.lid);
    expect(PIP_MOODS.thinking.blinkMs).toBeGreaterThan(PIP_MOODS.idle.blinkMs);
    expect(PIP_MOODS.working.gaze).toBe("stream");
    expect(PIP_MOODS.done.lid).toBeGreaterThan(0.4);
    expect(PIP_MOODS.error.pupil).toBeLessThan(PIP_MOODS.idle.pupil);
    expect(PIP_MOODS.error.lid).toBe(0);
    expect(PIP_MOODS.dreaming.lid).toBe(1);
    expect(PIP_MOODS.waking.lid).toBe(1);
    expect(PIP_MOODS.curious.pupil).toBeGreaterThan(PIP_MOODS.idle.pupil);
    expect(Math.abs(PIP_MOODS.curious.tilt)).toBeGreaterThanOrEqual(2);
  });

  it("keeps cheer, startle and sleep on sprite frames", () => {
    expect(moodHoldsFrame("listening")).toBe(true);
    expect(moodHoldsFrame("thinking")).toBe(true);
    expect(moodHoldsFrame("working")).toBe(true);
    expect(moodHoldsFrame("dreaming")).toBe(false);
    expect(moodHoldsFrame("waking")).toBe(true);
    expect(clampTilt(9)).toBe(4);
    expect(clampTilt(-9)).toBe(-4);
  });
});
