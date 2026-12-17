#!/usr/bin/env node
// Sets the app version everywhere it is written down, so a release tag matches:
//   npm run version:set 0.2.0
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error("Usage: npm run version:set <major.minor.patch>");
  process.exit(1);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const edit = (path, fn) => {
  const file = join(root, path);
  const before = readFileSync(file, "utf8");
  const after = fn(before);
  if (after === before) throw new Error(`${path}: version not found`);
  writeFileSync(file, after);
  console.log(`  ${path}`);
};
const json = (path, fn) =>
  edit(path, (text) => {
    const data = JSON.parse(text);
    fn(data);
    return JSON.stringify(data, null, 2) + "\n";
  });

console.log(`Setting version ${version}`);
json("package.json", (d) => (d.version = version));
json("package-lock.json", (d) => {
  d.version = version;
  if (d.packages?.[""]) d.packages[""].version = version;
});
json("src-tauri/tauri.conf.json", (d) => (d.version = version));
edit("src-tauri/Cargo.toml", (t) => t.replace(/^version = ".*?"/m, `version = "${version}"`));
edit("src-tauri/Cargo.lock", (t) =>
  t.replace(/(\[\[package\]\]\nname = "outrein"\nversion = )".*?"/, `$1"${version}"`),
);
console.log(`Next: add "## [${version}]" to CHANGELOG.md, then tag v${version}.`);
