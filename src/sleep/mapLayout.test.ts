import { describe, expect, it } from "vitest";
import { NIGHT_MAP } from "./fixture";
import { MAP_H, MAP_W, describe as summarise, layout, neighbours } from "./mapLayout";

describe("night map layout", () => {
  it("places every point inside the plate, the same way each time", () => {
    const a = layout(NIGHT_MAP);
    const b = layout(NIGHT_MAP);
    expect(a.nodes).toHaveLength(NIGHT_MAP.nodes.length);
    for (const n of a.nodes) {
      expect(n.x).toBeGreaterThan(0);
      expect(n.x).toBeLessThan(MAP_W);
      expect(n.y).toBeGreaterThan(0);
      expect(n.y).toBeLessThan(MAP_H);
    }
    expect(a.nodes.map((n) => [n.x, n.y])).toEqual(b.nodes.map((n) => [n.x, n.y]));
  });

  it("keeps you at the centre and each project's facts on its side", () => {
    const lay = layout(NIGHT_MAP);
    const you = lay.byId.get("you")!;
    expect(you.x).toBeCloseTo(lay.frame.cx, 0);
    const project = lay.byId.get("p:pp1")!;
    const fact = lay.byId.get("f:w2")!;
    // A Breakout fact sits nearer Breakout than the other projects.
    const d = (p: { x: number; y: number }) => Math.hypot(p.x - fact.x, p.y - fact.y);
    expect(d(project)).toBeLessThan(d(lay.byId.get("p:pp2")!));
    expect(d(project)).toBeLessThan(d(lay.byId.get("p:pp3")!));
  });

  it("draws echoes as arcs and engraves outward from you", () => {
    const lay = layout(NIGHT_MAP);
    const bridge = lay.links.find((l) => l.kind === "bridge")!;
    expect(bridge.d).toContain("Q");
    expect(lay.byId.get("you")!.depth).toBe(0);
    expect(lay.byId.get("f:w1")!.depth).toBeGreaterThan(lay.byId.get("m:p1")!.depth);
    expect(neighbours(lay, "f:w1").has("k:o1")).toBe(true);
    expect(summarise(NIGHT_MAP)).toMatchObject({ bridges: 5, echoes: 2, preferences: 3 });
  });
});
