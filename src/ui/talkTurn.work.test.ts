import { describe, expect, it } from "vitest";
import { micOpen, type Turn } from "./talkTurn";

const idle: Turn = { on: true, muted: false, asks: false, working: false, speaking: false, pending: false, barge: true };

describe("listening while work runs", () => {
  it("opens the microphone while the agent works when two-stage is on", () => {
    expect(micOpen({ ...idle, working: true, workListen: true })).toBe(true);
  });

  it("still closes the microphone for a permission while work runs", () => {
    expect(micOpen({ ...idle, working: true, workListen: true, asks: true })).toBe(false);
  });
});
