#!/usr/bin/env node
/**
 * The checks a pull request must pass, in one command. ci.yml runs its steps
 * through this file too, so the two can't drift apart.
 *
 *   npm run check                 everything
 *   npm run check -- web          types, build, screen tests, bench
 *   npm run check -- rust         format, lint, tests, gallery
 *   npm run check -- build lint   just these
 */
import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { tidyHere } from "./tidy-builds.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const manifest = ["--manifest-path", "src-tauri/Cargo.toml"];

/** In the order they run: quick ones first within each half. */
export const CHECKS = [
  { id: "build", group: "web", command: ["npm", "run", "build"] },
  { id: "mobile", group: "web", command: ["npm", "run", "mobile:build"] },
  { id: "tests", group: "web", command: ["npm", "test"] },
  { id: "bench", group: "web", command: ["npm", "run", "bench", "--", "--self-test"] },
  { id: "format", group: "rust", command: ["cargo", "fmt", ...manifest, "--", "--check"] },
  { id: "lint", group: "rust", command: ["cargo", "clippy", ...manifest, "--all-targets", "--", "-D", "warnings"] },
  { id: "rust-tests", group: "rust", command: ["cargo", "test", ...manifest] },
  // They share the Mac app's build folder, since most of what they need is the same.
  { id: "link-tests", group: "rust", command: ["cargo", "test", "--manifest-path", "phone-link/Cargo.toml", "--target-dir", "src-tauri/target"] },
  { id: "phone-tests", group: "rust", command: ["cargo", "test", "--manifest-path", "mobile/src-tauri/Cargo.toml", "--target-dir", "src-tauri/target"] },
  // After the Rust tests, which have already built the program this runs.
  { id: "gallery", group: "rust", command: ["npm", "run", "gallery:check"] },
];

/** The checks named by id or group, in the order above. No names means all. */
export function pickChecks(names) {
  for (const name of names) {
    if (!CHECKS.some((check) => check.id === name || check.group === name)) {
      const known = ["web", "rust", ...CHECKS.map((check) => check.id)].join(", ");
      throw new Error(`There is no check called "${name}". Pick from: ${known}`);
    }
  }
  if (!names.length) return CHECKS;
  return CHECKS.filter((check) => names.includes(check.id) || names.includes(check.group));
}

function main() {
  let checks;
  try {
    checks = pickChecks(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exit(2);
  }
  // tauri-build wants the frontend folder to exist, even when it is empty.
  mkdirSync(join(root, "dist"), { recursive: true });
  mkdirSync(join(root, "mobile/dist"), { recursive: true });
  const results = [];
  for (const { id, command } of checks) {
    console.log(`\n> ${command.join(" ")}`);
    const started = Date.now();
    const { status } = spawnSync(command[0], command.slice(1), { cwd: root, stdio: "inherit" });
    results.push({ id, passed: status === 0, seconds: Math.round((Date.now() - started) / 1000) });
  }
  // CI starts from a saved cache each time, so nothing piles up there.
  if (!process.env.CI && checks.some((check) => check.group === "rust")) tidyHere();
  console.log("");
  for (const { id, passed, seconds } of results) {
    console.log(`${passed ? "✓" : "✗"} ${id.padEnd(10)} ${seconds}s`);
  }
  if (results.some((result) => !result.passed)) process.exit(1);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
