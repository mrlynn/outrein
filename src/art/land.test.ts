import { describe, expect, it } from "vitest";
import { bandOffset, cameraFor, land, LANDMARKS, NEAR_PERIOD, seasonOf, timeOfDay, VIEW_W, weatherFor } from "./land";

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

  it("builds every season, and the seasons differ", () => {
    const near = (s: Parameters<typeof land>[2]) => land("day", 23, s).bands.find((b) => b.id === "near")!;
    const ds = (["winter", "spring", "summer", "autumn"] as const).map((s) => {
      const l = land("day", 23, s);
      expect(l.season).toBe(s);
      for (const b of l.bands) for (const st of b.strokes) expect(st.d).not.toMatch(/NaN|Infinity/);
      return near(s).strokes.map((st) => st.d).join("");
    });
    expect(new Set(ds).size).toBe(4);
  });

  it("keeps the landmarks apart on the long plate", () => {
    const xs = Object.values(LANDMARKS).sort((a, b) => a - b);
    for (let i = 1; i < xs.length; i++) expect(xs[i] - xs[i - 1]).toBeGreaterThanOrEqual(300);
    expect(xs[xs.length - 1]).toBeLessThan(NEAR_PERIOD);
  });

  it("reads the season from the month, northern hemisphere", () => {
    expect([0, 3, 6, 9, 11].map((m) => seasonOf(new Date(2026, m, 10)))).toEqual(["winter", "spring", "summer", "autumn", "winter"]);
  });

  it("keeps one weather all day, and mostly clear", () => {
    expect(weatherFor(new Date(2026, 11, 16, 8))).toBe(weatherFor(new Date(2026, 11, 16, 22)));
    const days = Array.from({ length: 365 }, (_, i) => weatherFor(new Date(2026, 0, 1 + i)));
    const clear = days.filter((w) => w === "clear").length;
    expect(clear).toBeGreaterThan(250);
    // Snow only falls in winter.
    days.forEach((w, i) => {
      if (w === "snow") expect(seasonOf(new Date(2026, 0, 1 + i))).toBe("winter");
    });
  });
});
