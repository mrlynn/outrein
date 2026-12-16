import { describe, expect, it } from "vitest";
import { bandOffset, cameraFor, land, LANDMARKS, NEAR_PERIOD, timeOfDay, VIEW_W } from "./land";

describe("the long plate", () => {
  it("builds every time of day with clean path data", () => {
    for (const t of ["dawn", "day", "dusk", "night"] as const) {
      const l = land(t);
      expect(l.bands.map((b) => b.id)).toEqual(["sky", "clouds", "far", "mid", "near", "fore"]);
      for (const b of l.bands) for (const s of b.strokes) expect(s.d).not.toMatch(/NaN|Infinity/);
    }
  });

  it("is the same land every time for a seed", () => {
    expect(land("dusk", 5).bands[4].strokes[0].d).toBe(land("dusk", 5).bands[4].strokes[0].d);
  });

  it("keeps every band offset inside its period, even going backwards", () => {
    for (const cam of [-5000, -1, 0, 1234.5, 99999]) {
      for (const b of land("day").bands) {
        const o = bandOffset(b, cam);
        expect(o).toBeGreaterThanOrEqual(0);
        expect(o).toBeLessThan(b.period);
      }
    }
  });

  it("centres each landmark in the view", () => {
    for (const [k, x] of Object.entries(LANDMARKS)) {
      const off = bandOffset({ period: NEAR_PERIOD, depth: 1 }, cameraFor(k as keyof typeof LANDMARKS));
      expect((x - off + NEAR_PERIOD) % NEAR_PERIOD).toBeCloseTo(VIEW_W / 2);
    }
  });

  it("maps the clock to a time of day", () => {
    expect([4, 6, 12, 18, 23].map(timeOfDay)).toEqual(["night", "dawn", "day", "dusk", "night"]);
  });
});
