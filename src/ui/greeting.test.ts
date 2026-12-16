import { describe, expect, it } from "vitest";
import { pickGreeting, placeFor } from "./greeting";

const at = (d: number, h: number) => new Date(2026, 11, d, h, 0); // Dec 2026: the 15th is a Tuesday, the 19th a Saturday

describe("pickGreeting", () => {
  it("says something late at night under the window plate, whatever else is going on", () => {
    const g = pickGreeting({ now: at(15, 23), working: 2, review: { count: 1, title: "x" } });
    expect(g.why).toBe("late");
    expect(g.plate).toEqual({ story: "window" });
    expect(pickGreeting({ now: at(16, 2) }).why).toBe("late");
  });

  it("puts working threads ahead of reviews, with the windmill", () => {
    const g = pickGreeting({ now: at(15, 10), working: 2, review: { count: 1, title: "x" } });
    expect(g.why).toBe("working");
    expect(g.plate).toEqual({ story: "windmill" });
    expect(g.text).toMatch(/Two threads|threads/);
  });

  it("names a single review and pictures dusk in the evening, fields by day", () => {
    const evening = pickGreeting({ now: at(15, 19), review: { count: 1, title: "Draw up the bed plan." } });
    expect(evening.plate).toEqual({ story: "dusk" });
    expect(evening.text).toContain("“Draw up the bed plan”");
    expect(pickGreeting({ now: at(15, 10), review: { count: 3, title: "x" } }).plate).toEqual({ story: "fields" });
  });

  it("mentions last night's sleep in the morning only", () => {
    const night = { pending: 2, endedAt: "2026-12-15T05:00:00Z" };
    const g = pickGreeting({ now: at(15, 8), night });
    expect(g.why).toBe("slept");
    expect(g.plate).toEqual({ scene: "dreaming" });
    expect(g.text).toContain("2 memory changes are waiting");
    expect(pickGreeting({ now: at(15, 15), night }).why).not.toBe("slept");
  });

  it("welcomes the person back after three days or more, with the gate", () => {
    const g = pickGreeting({ now: at(15, 9), lastSeen: at(11, 9) });
    expect(g.why).toBe("away");
    expect(g.plate).toEqual({ story: "gate" });
    expect(pickGreeting({ now: at(15, 9), lastSeen: at(14, 9) }).why).toBe("morning");
  });

  it("knows a weekend, and a project with a goal on a weekday", () => {
    expect(pickGreeting({ now: at(19, 11) }).plate).toEqual({ story: "harbor" });
    const p = pickGreeting({ now: at(15, 14), project: { name: "Garden", goal: "Grow tomatoes" } });
    expect(p.why).toBe("project");
    expect(p.text).toContain("Garden");
    expect(pickGreeting({ now: at(15, 14), project: { name: "Garden", goal: " " } }).why).toBe("afternoon");
  });

  it("falls back to the time of day", () => {
    expect(pickGreeting({ now: at(16, 9) }).plate).toEqual({ scene: "dawn" });
    expect(pickGreeting({ now: at(16, 19) }).plate).toEqual({ story: "dusk" });
  });

  it("holds a wording all day and uses the name on some days, never all", () => {
    expect(pickGreeting({ now: new Date(2026, 11, 16, 9) }).text).toBe(pickGreeting({ now: new Date(2026, 11, 16, 11) }).text);
    const named = Array.from({ length: 12 }, (_, i) => pickGreeting({ now: new Date(2026, 11, 1 + i, 19), name: "Michael" }).text);
    const withName = named.filter((t) => t.includes("Michael")).length;
    expect(withName).toBeGreaterThan(0);
    expect(withName).toBeLessThan(named.length);
    expect(Array.from({ length: 12 }, (_, i) => pickGreeting({ now: new Date(2026, 11, 1 + i, 19) }).text).some((t) => t.includes("undefined"))).toBe(false);
  });
});

describe("placeFor", () => {
  it("rests the long plate on the place each greeting is about", () => {
    expect(placeFor(undefined)).toBe("windmill");
    expect(placeFor({ scene: "dawn" })).toBe("windmill");
    expect(placeFor({ scene: "dreaming" })).toBe("village");
    expect(placeFor({ story: "window" })).toBe("lighthouse");
    expect(placeFor({ story: "dusk" })).toBe("village");
    expect(placeFor({ story: "harbor" })).toBe("harbor");
    expect(placeFor({ story: "gate" })).toBe("gate");
    expect(placeFor({ story: "fields" })).toBe("fields");
  });
});
