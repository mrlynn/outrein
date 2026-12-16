// Passes when money.js exports a working formatMoney, report.js uses it and
// has no formatting code of its own left, and the output is unchanged.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { expect, fileTests, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const here = import.meta.dirname;
const source = () => readFileSync(join(workspace, "src/report.js"), "utf8");

done([
  sameAsFixture(workspace, here, "src/data.js"),
  expect("node src/report.js prints the same report", () => {
    const out = spawnSync("node", ["src/report.js"], { cwd: workspace, encoding: "utf8" });
    const want = readFileSync(join(here, "expected.txt"), "utf8");
    return out.stdout === want || `got:\n${out.stdout}${out.stderr}`;
  }),
  fileTests(workspace, here, "hidden.test.js"),
  expect("report.js imports formatMoney from ./money.js", () =>
    /import\s*\{[^}]*\bformatMoney\b[^}]*\}\s*from\s*["']\.\/money(\.js)?["']/.test(source()),
  ),
  expect("report.js has no money formatting code left", () => {
    const left = ["padStart(2", "(\\d{3})", "toFixed", "Math.floor(abs"].filter((s) => source().includes(s));
    return left.length === 0 || `still contains ${left.join(", ")}`;
  }),
]);
