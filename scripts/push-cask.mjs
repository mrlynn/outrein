#!/usr/bin/env node
/**
 * Copy packaging/homebrew/Casks/outrein.rb into the public tap
 * mrlynn/homebrew-outrein. Used after a published release.
 *
 *   HOMEBREW_TAP_TOKEN=… node scripts/push-cask.mjs
 *
 * When HOMEBREW_TAP_TOKEN is missing, print a skip message and exit 0.
 */
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { CASK_PATH } from "./update-cask.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const TAP_REPO = "mrlynn/homebrew-outrein";
export const TAP_SECRET = "HOMEBREW_TAP_TOKEN";
export const TAP_README_PATH = join(root, "packaging/homebrew/README.md");

export function skipMessage() {
  return [
    `${TAP_SECRET} is not set. Skipping the push to ${TAP_REPO}.`,
    `Create a fine-grained token with Contents: Read and write on ${TAP_REPO} only,`,
    `add it as a repository secret named ${TAP_SECRET} on mrlynn/outrein, then re-run.`,
    "See docs/install.md.",
  ].join(" ");
}

function run(command, args, options = {}) {
  return spawnSync(command, args, { encoding: "utf8", ...options });
}

function git(cwd, args, token) {
  const result = run("git", args, { cwd });
  if (result.status !== 0) {
    const raw = (result.stderr || result.stdout || `git ${args.join(" ")} failed`).trim();
    throw new Error(token ? raw.split(token).join("***") : raw);
  }
  return (result.stdout ?? "").trim();
}

/** Clone the tap, write the cask (and a README if the tap has none), commit, push. */
export function pushCask({ token = process.env[TAP_SECRET], dryRun = false } = {}) {
  if (!token) {
    console.log(skipMessage());
    return { skipped: true };
  }
  if (!existsSync(CASK_PATH)) throw new Error(`Missing ${CASK_PATH}`);
  if (dryRun) {
    console.log(`Would push Casks/outrein.rb to ${TAP_REPO}`);
    return { skipped: false, dryRun: true };
  }

  const dir = mkdtempSync(join(tmpdir(), "outrein-tap-"));
  const remote = `https://x-access-token:${token}@github.com/${TAP_REPO}.git`;
  const cloned = run("git", ["clone", "--depth", "1", remote, dir]);
  if (cloned.status !== 0) {
    mkdirSync(dir, { recursive: true });
    git(dir, ["init"], token);
    git(dir, ["remote", "add", "origin", remote], token);
  }

  mkdirSync(join(dir, "Casks"), { recursive: true });
  copyFileSync(CASK_PATH, join(dir, "Casks/outrein.rb"));
  const readme = join(dir, "README.md");
  if (!existsSync(readme) && existsSync(TAP_README_PATH)) {
    copyFileSync(TAP_README_PATH, readme);
  }

  git(dir, ["config", "user.name", "github-actions[bot]"], token);
  git(dir, ["config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com"], token);
  const files = ["Casks/outrein.rb"];
  if (existsSync(readme)) files.push("README.md");
  git(dir, ["add", ...files], token);
  const dirty = git(dir, ["status", "--porcelain"], token);
  if (!dirty) {
    console.log(`${TAP_REPO} already has this cask.`);
    return { skipped: false, changed: false };
  }
  const version = readFileSync(CASK_PATH, "utf8").match(/version "([^"]+)"/)?.[1] ?? "unknown";
  git(dir, ["commit", "-m", `Outrein ${version}`], token);
  let branch = "main";
  try {
    const current = git(dir, ["rev-parse", "--abbrev-ref", "HEAD"], token);
    if (current && current !== "HEAD") branch = current;
  } catch {
    // An empty tap has no commits yet.
  }
  if (branch !== "main") git(dir, ["branch", "-M", "main"], token);
  else {
    try {
      git(dir, ["checkout", "-B", "main"], token);
    } catch {
      git(dir, ["branch", "-M", "main"], token);
    }
  }
  git(dir, ["push", "-u", "origin", "main"], token);
  console.log(`Pushed Casks/outrein.rb to ${TAP_REPO}`);
  return { skipped: false, changed: true };
}

const entry = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (entry) {
  try {
    pushCask({ dryRun: process.argv.includes("--dry-run") });
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exit(1);
  }
}
