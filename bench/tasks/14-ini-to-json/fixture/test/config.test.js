import { test } from "node:test";
import assert from "node:assert/strict";
import { loadConfig } from "../src/config.js";

test("loads the settings", () => {
  const c = loadConfig();
  assert.equal(c.server.port, 8088);
  assert.equal(c.server.debug, false);
  assert.equal(c.cache.enabled, true);
  assert.equal(c.cache.dir, "/var/tmp/app-cache");
});
