import { test } from "node:test";
import assert from "node:assert/strict";
import { orderTotal } from "../src/orders.js";

test("adds up the lines", async () => {
  assert.equal(await orderTotal([{ sku: "apple", qty: 2 }, { sku: "fig", qty: 1 }]), 550);
});

test("an empty order is 0", async () => {
  assert.equal(await orderTotal([]), 0);
});
