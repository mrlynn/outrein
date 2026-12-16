import { test } from "node:test";
import assert from "node:assert/strict";
import { LRUCache } from "./src/lru.js";

test("capacity is checked", () => {
  for (const bad of [0, -1, 1.5, "2", undefined]) assert.throws(() => new LRUCache(bad), RangeError);
});

test("get, set, size, keys", () => {
  const c = new LRUCache(3);
  c.set("a", 1);
  c.set("b", 2);
  c.set("c", 3);
  assert.equal(c.size, 3);
  assert.equal(c.get("a"), 1);
  assert.deepEqual(c.keys(), ["b", "c", "a"]);
  assert.equal(c.get("zz"), undefined);
});

test("eviction order and onEvict", () => {
  const evicted = [];
  const c = new LRUCache(2, { onEvict: (k, v) => evicted.push([k, v]) });
  c.set("a", 1);
  c.set("b", 2);
  c.get("a");
  c.set("c", 3);
  assert.deepEqual(evicted, [["b", 2]]);
  assert.equal(c.has("b"), false);
});

test("has doesn't change recency", () => {
  const c = new LRUCache(2);
  c.set("a", 1);
  c.set("b", 2);
  assert.equal(c.has("a"), true);
  c.set("c", 3);
  assert.equal(c.has("a"), false);
});

test("replacing refreshes recency without evicting or calling onEvict", () => {
  let calls = 0;
  const c = new LRUCache(2, { onEvict: () => calls++ });
  c.set("a", 1);
  c.set("b", 2);
  c.set("a", 10);
  assert.equal(c.size, 2);
  assert.equal(calls, 0);
  c.set("c", 3);
  assert.deepEqual(c.keys(), ["a", "c"]);
  assert.equal(c.get("a"), 10);
  assert.equal(calls, 1);
});

test("delete", () => {
  let calls = 0;
  const c = new LRUCache(2, { onEvict: () => calls++ });
  c.set("a", 1);
  assert.equal(c.delete("a"), true);
  assert.equal(c.delete("a"), false);
  assert.equal(c.size, 0);
  assert.equal(calls, 0);
});
