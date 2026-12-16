// Passes when config.json holds the same typed values, config.ini and
// src/ini.js are gone, nothing imports ini.js, and the tests pass.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, run, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const want = {
  server: { host: "127.0.0.1", port: 8088, debug: false },
  cache: { enabled: true, ttl_seconds: 300, dir: "/var/tmp/app-cache" },
};
const sorted = (v) =>
  v && typeof v === "object" && !Array.isArray(v)
    ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, sorted(v[k])]))
    : v;
done([
  sameAsFixture(workspace, import.meta.dirname, "test/config.test.js"),
  run(workspace, "npm test --silent", "npm test"),
  expect("config.json has the same values", () => {
    const got = JSON.parse(readFileSync(join(workspace, "config.json"), "utf8"));
    return JSON.stringify(sorted(got)) === JSON.stringify(sorted(want)) || `got ${JSON.stringify(got)}`;
  }),
  expect("config.ini is gone", () => !existsSync(join(workspace, "config.ini")) || "still there"),
  expect("src/ini.js is gone", () => !existsSync(join(workspace, "src/ini.js")) || "still there"),
  expect("src/config.js reads config.json", () => {
    const src = readFileSync(join(workspace, "src/config.js"), "utf8");
    return (src.includes("config.json") && !src.includes("ini")) || "src/config.js still mentions ini";
  }),
]);
