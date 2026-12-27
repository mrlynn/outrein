import { describe, expect, it } from "vitest";
import { LOOKS } from "../AssistantBird";
import { ASSISTANT_EYES, ASSISTANT_LOOK_LIST, assistantEyes } from "./assistantEyes";

describe("assistant eye table", () => {
  it("has a measured frame-0 set for every look", () => {
    expect(ASSISTANT_LOOK_LIST.sort()).toEqual(Object.keys(LOOKS).sort());
    for (const look of Object.keys(LOOKS)) {
      const set = assistantEyes(look);
      expect(set, look).toBeTruthy();
      expect(set?.scene).toBe(LOOKS[look].scene);
      expect(set?.frame).toBe(0);
      expect(set?.eyes.length).toBeGreaterThan(0);
      expect(set?.visible).toBe("both");
      for (const eye of set!.eyes) {
        expect(eye.cx).toBeGreaterThan(80);
        expect(eye.cx).toBeLessThan(250);
        expect(eye.cy).toBeGreaterThan(70);
        expect(eye.cy).toBeLessThan(140);
        expect(eye.rx).toBeGreaterThan(5);
        expect(eye.ry).toBeGreaterThan(5);
        expect(eye.pupil).toBeGreaterThan(4);
      }
    }
    expect(ASSISTANT_EYES.reader.eyes).toHaveLength(2);
    expect(ASSISTANT_EYES.lens.eyes).toHaveLength(2);
    expect(ASSISTANT_EYES.glasses.eyes).toHaveLength(2);
    expect(ASSISTANT_EYES.garden.eyes).toHaveLength(2);
  });
});
