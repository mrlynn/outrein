import { describe, expect, it } from "vitest";
import { vignette, _internal } from "./vignette";
import { engrave } from "./engrave";

describe("vignette", () => {
  it.each(["tree", "path", "lantern"] as const)("draws a small, repeatable %s plate", (kind) => {
    const plate = vignette(kind);
    expect(plate).toEqual(vignette(kind));
    expect(plate.width).toBe(240);
    expect(plate.strokes.length).toBeGreaterThan(2);
    expect(plate.strokes.length).toBeLessThan(20);
    expect(plate.strokes.every((s) => s.d.length > 0)).toBe(true);
  });

  it("takes spans out of spans", () => {
    expect(_internal.minus([[0, 10]], [[3, 5]])).toEqual([
      [0, 3],
      [5, 10],
    ]);
    expect(_internal.minus([[0, 10]], [[-1, 11]])).toEqual([]);
  });
});

describe("dreaming plate", () => {
  it("is the night land under more cloud", () => {
    const clouds = (p: ReturnType<typeof engrave>) => p.strokes.filter((s) => s.layer === "cloud").reduce((n, s) => n + s.d.length, 0);
    const dreaming = engrave({ scene: "dreaming" });
    expect(dreaming.strokes.some((s) => s.layer === "stars")).toBe(true);
    expect(clouds(dreaming)).toBeGreaterThan(clouds(engrave({ scene: "night" })));
  });
});

describe("story plates", () => {
  it.each(["fields", "windmill", "dusk", "window", "harbor", "gate"] as const)("draws %s the same way every time", async (kind) => {
    const { story } = await import("./scenes");
    const plate = story(kind);
    expect(plate).toEqual(story(kind));
    expect(plate.strokes.some((s) => s.knock)).toBe(true);
    expect(plate.strokes.length).toBeLessThan(80);
  });

  it("gives the windmill a hub to turn its sails about", async () => {
    const { story } = await import("./scenes");
    const plate = story("windmill");
    expect(plate.sailHub).toBeDefined();
    expect(plate.strokes.some((s) => s.layer === "sails")).toBe(true);
  });
});
