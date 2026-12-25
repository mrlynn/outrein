import { expect, it } from "vitest";
import { dollars, exact, perMillion } from "./dollars";

it("says small sums in words", () => {
  expect([0, 0.0011, 0.01, 0.034, 0.996, 1.2].map(dollars)).toEqual([
    "nothing",
    "less than a cent",
    "1 cent",
    "3 cents",
    "$1.00",
    "$1.20",
  ]);
  expect(exact(0.4)).toBe("$0.40");
  expect([0, 0.075, 0.6].map(perMillion)).toEqual(["free", "$0.075", "$0.60"]);
});
