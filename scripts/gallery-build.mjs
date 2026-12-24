#!/usr/bin/env node
/**
 * Pack gallery recipe folders and rewrite gallery/index.json.
 * Uses the same Rust validator as the app, through the CLI.
 *
 *   npm run gallery:build
 *   npm run gallery:check
 */
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const check = process.argv.includes("--check");
const dir = join(root, "gallery");
const args = [
  "run",
  "--quiet",
  "--manifest-path",
  join(root, "src-tauri", "Cargo.toml"),
  "--",
  "recipe",
  check ? "gallery-check" : "gallery-build",
  "--dir",
  dir,
];
const result = spawnSync("cargo", args, { stdio: "inherit" });
process.exit(result.status ?? 1);
