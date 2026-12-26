import { describe, expect, it } from "vitest";
import { PIP_FRAME0_EYES } from "./pipEyes";
import { PIP_PUPIL_TRAVEL } from "./pipEyes";
import { clampPupil, lookOffset, nextBlink, pipSeed, rigAllowed } from "./pipRigMath";

describe("seeded blinks", () => {
  it("is deterministic per id and differs across ids", () => {
    const a = [0, 1, 2, 3, 4].map((n) => nextBlink("pip", n));
    const again = [0, 1, 2, 3, 4].map((n) => nextBlink("pip", n));
    const b = [0, 1, 2, 3, 4].map((n) => nextBlink("sidebar", n));
    expect(again).toEqual(a);
    expect(b).not.toEqual(a);
    expect(pipSeed("pip")).not.toBe(pipSeed("sidebar"));
    expect(a.some((blink) => blink.double) || [5, 6, 7, 8, 9, 10, 11, 12].some((n) => nextBlink("pip", n).double)).toBe(true);
  });
});

describe("pupil offset", () => {
  it("clamps travel to the eye", () => {
    const eye = PIP_FRAME0_EYES.near;
    const far = clampPupil(40, -30, eye);
    expect(Math.hypot(far.x / (eye.rx * PIP_PUPIL_TRAVEL), far.y / (eye.ry * PIP_PUPIL_TRAVEL))).toBeLessThanOrEqual(1.0001);
    const look = lookOffset(eye, { left: 0, top: 0, width: 160, height: 160 }, { x: 800, y: -200 });
    expect(Math.hypot(look.x / (eye.rx * PIP_PUPIL_TRAVEL), look.y / (eye.ry * PIP_PUPIL_TRAVEL))).toBeLessThanOrEqual(1.0001);
    expect(lookOffset(eye, { left: 0, top: 0, width: 160, height: 160 }, null)).toEqual({ x: 0, y: 0 });
  });
});

describe("rig gating", () => {
  const base = {
    illustrated: true,
    size: 64,
    still: false,
    paused: false,
    style: "illustrated",
    reducedMotion: false,
    lowPower: false,
    documentHidden: false,
    windowBlurred: false,
  };
  it("allows a living illustrated bird at 40px and up", () => {
    expect(rigAllowed(base)).toBe(true);
    expect(rigAllowed({ ...base, size: 40 })).toBe(true);
  });
  it("stays still under reduced motion, still, hidden, pixel, low power, hidden document, blur, and size under 40", () => {
    expect(rigAllowed({ ...base, reducedMotion: true })).toBe(false);
    expect(rigAllowed({ ...base, style: "still" })).toBe(false);
    expect(rigAllowed({ ...base, still: true })).toBe(false);
    expect(rigAllowed({ ...base, style: "hidden" })).toBe(false);
    expect(rigAllowed({ ...base, style: "pixel", illustrated: false })).toBe(false);
    expect(rigAllowed({ ...base, lowPower: true })).toBe(false);
    expect(rigAllowed({ ...base, documentHidden: true })).toBe(false);
    expect(rigAllowed({ ...base, windowBlurred: true })).toBe(false);
    expect(rigAllowed({ ...base, size: 39 })).toBe(false);
    expect(rigAllowed({ ...base, paused: true })).toBe(false);
  });
});
