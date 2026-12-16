import { test } from "node:test";
import assert from "node:assert/strict";
import { subtotal, discount, total } from "../src/cart.js";

test("subtotal adds price times quantity", () => {
  assert.equal(subtotal([{ price: 250, qty: 2 }, { price: 100, qty: 1 }]), 600);
});

test("no discount under $100", () => {
  assert.equal(discount(9999), 0);
});

test("an order of exactly $100 gets 10% off", () => {
  assert.equal(total([{ price: 5000, qty: 2 }]), 9000);
});

test("large orders get 10% off", () => {
  assert.equal(total([{ price: 12345, qty: 1 }]), 11110);
});
