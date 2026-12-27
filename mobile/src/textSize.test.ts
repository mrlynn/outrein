import { expect, test } from "vitest";
import { larger } from "./useTextSize";

test("letters follow the phone, within reason", () => {
  expect(larger(17)).toBe(1);
  expect(larger(23)).toBeCloseTo(1.35);
  expect(larger(53)).toBe(1.6);
  expect(larger(14)).toBe(0.9);
  expect(larger(NaN)).toBe(1);
});
