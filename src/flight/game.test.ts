import { describe, expect, it } from "vitest";
import { birdX, code, flap, sequence, start, tick } from "./game";

describe("Pip’s Flight", () => {
  it("requires the whole sequence without a long delay", () => {
    const match = sequence();
    expect(code.some((k,i) => match(k, i*2000))).toBe(false);
    expect([...code.slice(0,8),"a","b"].some(k=>match(k,22000))).toBe(false);
    expect(code.map(k=>match(k,23000))).toEqual([...Array(9).fill(false), true]);
  });

  it("awards a bee once and a separate point for clearing the reeds", () => {
    const f = start();
    f.gates[0].x = birdX + 8;
    tick(f, 1/60);
    tick(f, 1/60);
    expect(f.score).toBe(3);
    f.gates[0].x = birdX - 32;
    tick(f, 1/60);
    tick(f, 1/60);
    expect(f.score).toBe(4);
    expect(f.lost).toBe(false);
  });

  it.each([5, 100, 300, 395])("ends the run at y=%i", y => {
    const f = start();
    f.gates[0].x = birdX;
    f.y = y;
    tick(f, 1/60);
    expect(f.lost).toBe(true);
  });

  it("allows a timed series of flaps to clear the first gap", () => {
    const f = start();
    for (let i=0; i<220 && !f.lost; i++) {
      if (f.y >= 200 && f.velocity >= 0) flap(f);
      tick(f, 1/60);
    }
    expect(f.lost).toBe(false);
    expect(f.gates[0].passed).toBe(true);
  });
});
