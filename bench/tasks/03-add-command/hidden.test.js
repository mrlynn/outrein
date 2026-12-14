import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

function cli(file, ...args) {
  return spawnSync("node", ["todo.js", ...args], { encoding: "utf8", env: { ...process.env, TODO_FILE: file } });
}

function fresh() {
  const file = join(mkdtempSync(join(tmpdir(), "todo-")), "todos.json");
  writeFileSync(file, JSON.stringify([{ text: "Buy milk" }, { text: "Write the report" }, { text: "Call the plumber" }]));
  return file;
}

test("done marks an item and list shows it", () => {
  const file = fresh();
  const done = cli(file, "done", "2");
  assert.equal(done.status, 0, done.stderr);
  assert.match(done.stdout, /Done: Write the report/);
  const list = cli(file, "list");
  assert.equal(list.status, 0);
  const lines = list.stdout.trim().split("\n");
  assert.deepEqual(lines, ["1. [ ] Buy milk", "2. [x] Write the report", "3. [ ] Call the plumber"]);
});

test("unknown numbers fail with exit code 1", () => {
  const file = fresh();
  for (const arg of ["9", "0"]) {
    const out = cli(file, "done", arg);
    assert.equal(out.status, 1, `done ${arg} should exit 1`);
    assert.ok(out.stderr.trim().length > 0, `done ${arg} should print to stderr`);
  }
  assert.ok(!readFileSync(file, "utf8").includes('"done": true'));
});

test("add still works and old files still load", () => {
  const file = fresh();
  assert.equal(cli(file, "add", "Walk", "the", "dog").status, 0);
  const list = cli(file, "list").stdout;
  assert.match(list, /4\. \[ \] Walk the dog/);
  const saved = JSON.parse(readFileSync(file, "utf8"));
  assert.equal(saved[3].text, "Walk the dog");
});
