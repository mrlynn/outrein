import { test } from "node:test";
import assert from "node:assert/strict";
import { slugify } from "../src/slugify.js";

test("basic", () => assert.equal(slugify("Hello World"), "hello-world"));
test("accents", () => assert.equal(slugify("Café Crème"), "cafe-creme"));
test("ampersand", () => assert.equal(slugify("Salt & Pepper"), "salt-and-pepper"));
test("runs collapse", () => assert.equal(slugify("a -- b!!c"), "a-b-c"));
test("trims dashes", () => assert.equal(slugify("  --Hi--  "), "hi"));
test("max length", () => assert.equal(slugify("abc def ghi", 5), "abc-d"));
test("no trailing dash after cut", () => assert.equal(slugify("abcd efgh", 5), "abcd"));
test("default length", () => assert.equal(slugify("x".repeat(80)).length, 60));
test("non-string throws", () => assert.throws(() => slugify(42), TypeError));
