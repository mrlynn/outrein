import { test } from "node:test";
import assert from "node:assert/strict";
import * as total from "./src/total.js";

test("both names work and agree", () => {
  const lines = [{ price: 3, qty: 7 }];
  assert.equal(typeof total.computeTotal, "function");
  assert.equal(typeof total.calcTotal, "function");
  assert.equal(total.calcTotal(lines), 21);
  assert.equal(total.computeTotal(lines), 21);
  assert.equal(total.calcTotalWithTax(lines, 0.5), 32);
});
