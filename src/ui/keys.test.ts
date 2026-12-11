import { describe, expect, it } from "vitest";
import { isActivateKey, rovingIndex } from "./keys";

describe("rovingIndex", () => {
  it("wraps arrows and jumps with Home and End", () => {
    expect(rovingIndex(0, 3, "ArrowRight")).toBe(1);
    expect(rovingIndex(0, 3, "ArrowUp")).toBe(2);
    expect(rovingIndex(2, 3, "ArrowDown")).toBe(0);
    expect(rovingIndex(1, 3, "Home")).toBe(0);
    expect(rovingIndex(1, 3, "End")).toBe(2);
    expect(rovingIndex(1, 3, "a")).toBeNull();
  });
});

describe("isActivateKey", () => {
  it("treats Enter and Space as activation", () => {
    expect(isActivateKey("Enter")).toBe(true);
    expect(isActivateKey(" ")).toBe(true);
    expect(isActivateKey("ArrowDown")).toBe(false);
  });
});
