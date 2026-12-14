// Helpers for task checks. A check is `node check.mjs WORKSPACE ANSWER_FILE`:
// it prints one line per condition and exits 0 only when every one holds.
// Checks live outside the workspace, so the agent can't read or edit them.

import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";

const TIMEOUT_MS = 120_000;

function result(ok, name, detail = "") {
  return { ok, name, detail: String(detail).trim().slice(-1500) };
}

/** Runs a shell command in the workspace. Passes when it exits 0 (or fails, with `expectFail`). */
export function run(workspace, command, name = command, { expectFail = false } = {}) {
  const out = spawnSync("bash", ["-c", command], {
    cwd: workspace,
    encoding: "utf8",
    timeout: TIMEOUT_MS,
  });
  const failed = out.status !== 0;
  const text = `${out.stdout ?? ""}\n${out.stderr ?? ""}`;
  return result(failed === expectFail, name, failed === expectFail ? "" : text);
}

/**
 * Copies a test file from the task folder into the workspace, runs it with
 * `node --test`, and removes it again.
 */
export function fileTests(workspace, taskDir, file, name = `hidden tests (${file})`) {
  const target = join(workspace, `.bench-${file}`);
  copyFileSync(join(taskDir, file), target);
  try {
    return run(workspace, `node --test ${JSON.stringify(`.bench-${file}`)}`, name);
  } finally {
    rmSync(target, { force: true });
  }
}

/** Passes when a file in the workspace still matches the task's fixture. */
export function sameAsFixture(workspace, taskDir, rel) {
  const now = join(workspace, rel);
  if (!existsSync(now)) return result(false, `${rel} unchanged`, "the file is gone");
  const same = readFileSync(now).equals(readFileSync(join(taskDir, "fixture", rel)));
  return result(same, `${rel} unchanged`, same ? "" : "the file was edited");
}

/** Passes when `test` returns true (or a string to explain a failure). */
export function expect(name, test) {
  try {
    const value = test();
    return result(value === true, name, value === true ? "" : value || "false");
  } catch (err) {
    return result(false, name, err.message);
  }
}

/** Prints the results and exits. */
export function done(results) {
  for (const r of results) {
    console.log(`${r.ok ? "PASS" : "FAIL"} ${r.name}${r.detail ? `\n${r.detail.replace(/^/gm, "    ")}` : ""}`);
  }
  process.exit(results.every((r) => r.ok) ? 0 : 1);
}
