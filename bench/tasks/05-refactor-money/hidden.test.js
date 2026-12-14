import { test } from "node:test";
import assert from "node:assert/strict";
import { formatMoney } from "./src/money.js";
import { report } from "./src/report.js";

test("formatMoney", () => {
  assert.equal(formatMoney(0), "$0.00");
  assert.equal(formatMoney(5), "$0.05");
  assert.equal(formatMoney(123456789), "$1,234,567.89");
  assert.equal(formatMoney(-120000), "-$1,200.00");
});

test("report handles an empty list", () => {
  assert.equal(report([]), "Total  $0.00");
});
