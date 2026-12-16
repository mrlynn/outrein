import { test } from "node:test";
import assert from "node:assert/strict";
import { orderTotal } from "./src/orders.js";

test("all lines count", async () => {
  assert.equal(await orderTotal([{ sku: "pear", qty: 3 }, { sku: "plum", qty: 2 }, { sku: "apple", qty: 1 }]), 565);
});

test("an unknown sku rejects", async () => {
  await assert.rejects(orderTotal([{ sku: "kiwi", qty: 1 }]), /unknown sku/);
});
