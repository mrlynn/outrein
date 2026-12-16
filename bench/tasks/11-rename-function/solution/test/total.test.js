import { test } from "node:test";
import assert from "node:assert/strict";
import { computeTotal, calcTotalWithTax } from "../src/total.js";
import { Cart } from "../src/cart.js";
import { receipt } from "../src/receipt.js";

test("computeTotal sums lines", () => {
  assert.equal(computeTotal([{ price: 250, qty: 2 }, { price: 100, qty: 1 }]), 600);
});

test("tax", () => {
  assert.equal(calcTotalWithTax([{ price: 1000, qty: 1 }], 0.2), 1200);
});

test("cart and receipt", () => {
  const cart = new Cart().add(199, 3);
  assert.equal(cart.total(), 597);
  assert.equal(receipt(cart.lines), "Total: 5.97");
});
