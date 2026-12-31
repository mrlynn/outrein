import { describe, expect, it } from "vitest";
import { bargeCutsIn, clickCutsIn, micOpen, phaseOf, type Turn } from "./talkTurn";

const idle: Turn = { on: true, muted: false, asks: false, working: false, speaking: false, pending: false, barge: true };

describe("whose turn it is", () => {
  it("listens while Pip speaks only when cut-in can cancel his voice", () => {
    expect(micOpen({ ...idle, speaking: true, barge: true })).toBe(true);
    expect(micOpen({ ...idle, speaking: true, barge: false })).toBe(false);
    expect(micOpen({ ...idle, pending: true, barge: false })).toBe(false);
  });

  it("keeps the microphone closed while he thinks, for now", () => {
    expect(micOpen({ ...idle, working: true })).toBe(false);
  });

  it("closes the microphone for a permission, even if cut-in is on", () => {
    expect(micOpen({ ...idle, speaking: true, asks: true })).toBe(false);
    expect(bargeCutsIn({ ...idle, speaking: true, asks: true })).toBe(false);
  });

  it("lets a spoken cut-in stop Pip, and never treats it as a yes", () => {
    expect(bargeCutsIn({ ...idle, speaking: true })).toBe(true);
    expect(bargeCutsIn({ ...idle, speaking: true, asks: true })).toBe(false);
    expect(clickCutsIn("asking")).toBe(false);
    expect(clickCutsIn("speaking")).toBe(true);
    expect(clickCutsIn("thinking")).toBe(true);
  });

  it("still shows speaking while the microphone is open for a cut-in", () => {
    expect(phaseOf({ ...idle, speaking: true, recording: true, finishing: false })).toBe("speaking");
    expect(phaseOf({ ...idle, recording: true, finishing: false })).toBe("listening");
  });
});
