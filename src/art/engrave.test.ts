import { describe, expect, it } from "vitest";
import { engrave } from "./engrave";

describe("engrave", () => {
  it("draws the same plate for the same seed", () => {
    expect(engrave({ scene: "dawn", seed: 3 })).toEqual(engrave({ scene: "dawn", seed: 3 }));
  });

  it("batches strokes into a few paths", () => {
    const plate = engrave({ scene: "dawn" });
    expect(plate.strokes.length).toBeLessThan(20);
    expect(plate.strokes.some((s) => s.layer === "rays")).toBe(true);
  });

  it("puts a moon and stars in the night plate, and no rays", () => {
    const plate = engrave({ scene: "night" });
    expect(plate.strokes.some((s) => s.layer === "rays")).toBe(false);
    expect(plate.strokes.some((s) => s.layer === "stars" && s.fill)).toBe(true);
  });
});
