import { expect, it } from "vitest";
import { CHECKS, pickChecks } from "./check.mjs";

const ids = (names) => pickChecks(names).map((check) => check.id);

it("runs everything when no check is named", () => {
  expect(pickChecks([])).toEqual(CHECKS);
});

it("picks by half or by name, and keeps the order", () => {
  expect(ids(["web"])).toEqual(["build", "mobile", "tests", "bench"]);
  expect(ids(["gallery", "lint"])).toEqual(["lint", "gallery"]);
});

it("refuses a name it doesn't know instead of passing with nothing run", () => {
  expect(() => pickChecks(["lints"])).toThrow(/no check called "lints"/);
});
