import { test } from "node:test";
import assert from "node:assert/strict";
import { discount, total } from "./src/cart.js";

test("threshold boundary", () => {
  assert.equal(discount(10000), 1000);
  assert.equal(discount(9999), 0);
  assert.equal(discount(10001), 1000);
});

test("empty cart", () => {
  assert.equal(total([]), 0);
});
