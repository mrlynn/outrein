import { test } from "node:test";
import assert from "node:assert/strict";
import { isValidEmail } from "../src/validate.js";

for (const ok of ["ann@example.com", "a.b@mail.example.co.uk", "x@my-host.dev"]) {
  test(`accepts ${ok}`, () => assert.equal(isValidEmail(ok), true));
}
for (const bad of ["ann@", "@example.com", "ann@example", "ann example@x.com", "ann@@x.com", "ann@x..com", " ann@x.com"]) {
  test(`rejects ${JSON.stringify(bad)}`, () => assert.equal(isValidEmail(bad), false));
}
