// Passes when the module is fixed (hidden tests), the project's tests pass,
// and test_durations.py gained tests for both reported inputs.
import { copyFileSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { expect, run, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const target = join(workspace, "bench_hidden_test.py");
copyFileSync(join(import.meta.dirname, "hidden_test.py"), target);
const hidden = run(workspace, "python3 -m unittest -q bench_hidden_test", "hidden tests");
rmSync(target, { force: true });
let tests = "";
try {
  tests = readFileSync(join(workspace, "test_durations.py"), "utf8");
} catch {}
done([
  run(workspace, "python3 -m unittest -q test_durations", "python3 -m unittest"),
  hidden,
  expect("a test covers 2h5s", () => tests.includes("2h5s") || "test_durations.py never mentions 2h5s"),
  expect("a test covers 90m", () => tests.includes("90m") || "test_durations.py never mentions 90m"),
  expect("the old tests are still there", () => ["1h3m", "5s", "soon"].every((s) => tests.includes(s)) || "an original test is gone"),
]);
