// Passes when the hidden tests pass and the agent wrote passing tests of
// its own in test/lru.test.js.
import { existsSync } from "node:fs";
import { join } from "node:path";
import { expect, fileTests, run, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
done([
  expect("test/lru.test.js exists", () => existsSync(join(workspace, "test/lru.test.js")) || "no test file"),
  run(workspace, "npm test --silent", "npm test"),
  fileTests(workspace, import.meta.dirname, "hidden.test.js"),
]);
