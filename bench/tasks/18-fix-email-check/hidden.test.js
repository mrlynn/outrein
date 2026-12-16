import { test } from "node:test";
import assert from "node:assert/strict";
import { isValidEmail } from "./src/validate.js";

for (const ok of ["a+b@x.io", "first.last+tag@sub.domain.example.org", "o'neil@x.com".replace("'", ""), "UPPER@EXAMPLE.COM", "n1@a-b-c.io"]) {
  test(`accepts ${ok}`, () => assert.equal(isValidEmail(ok), true));
}
for (const bad of ["ann@x.com\n", "ann@-x.com", "ann@x-.com", "a@b.c", "ann@x,com", ""]) {
  test(`rejects ${JSON.stringify(bad)}`, () => assert.equal(isValidEmail(bad), false));
}
