#!/usr/bin/env node
/**
 * Deletes what old builds left in this checkout's build folder and no build
 * uses any more. `npm run check` does this after the Rust checks. By itself:
 *
 *   npm run tidy-builds
 *
 * It never touches the app, the libraries or anything used in the last days,
 * so the next build is as quick as before. See docs/build-space.md.
 */
import { lstatSync, readdirSync, rmSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const KEEP_DAYS = 2;

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** Null for what a build running right now has just removed. */
function look(read) {
  try {
    return read();
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

/**
 * The leftovers in a build folder: object files kept for a debugger, and the
 * notes for quick rebuilds (`incremental`) of a set-up nobody builds now.
 */
export function leftovers(target, now = Date.now()) {
  const before = now - KEEP_DAYS * 24 * 60 * 60 * 1000;
  const found = [];
  const walk = (dir) => {
    for (const entry of look(() => readdirSync(dir, { withFileTypes: true })) ?? []) {
      const path = join(dir, entry.name);
      if (entry.isDirectory() && basename(dir) === "incremental") {
        // Each build makes a new folder in here, which changes its date.
        if (look(() => lstatSync(path))?.mtimeMs < before) found.push(path);
      } else if (entry.isDirectory()) {
        walk(path);
      } else if (entry.isFile() && /\.rcgu\.(o|dwo)$/.test(entry.name)) {
        // ctime, because a build can link to an older file and keep its mtime.
        if (look(() => lstatSync(path))?.ctimeMs < before) found.push(path);
      }
    }
  };
  walk(target);
  return found;
}

export function tidy(target, now) {
  const found = leftovers(target, now);
  for (const path of found) rmSync(path, { recursive: true, force: true });
  return found.length;
}

export function tidyHere() {
  const count = tidy(process.env.CARGO_TARGET_DIR || join(root, "src-tauri/target"));
  if (count) console.log(`\nDeleted ${count} leftovers of builds from over ${KEEP_DAYS} days ago.`);
  return count;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  if (!tidyHere()) console.log("Nothing to tidy.");
}
