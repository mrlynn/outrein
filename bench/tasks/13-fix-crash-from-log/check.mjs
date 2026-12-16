// Passes when the report runs on the data and on a second hidden file with
// a different missing region, prints 0.00 for it, and the data is unchanged.
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const report = (file) => spawnSync("node", ["report.js", file], { cwd: workspace, encoding: "utf8" });
const first = report("data/sales.json");
const dir = mkdtempSync(join(tmpdir(), "sales-"));
const other = join(dir, "sales.json");
writeFileSync(other, JSON.stringify({ regions: [{ id: "a", name: "Alpha" }, { id: "b", name: "Beta" }], sales: { b: [{ amount: 2.5 }] } }));
const second = report(other);
const lines = (out) => out.stdout.trim().split("\n").map((l) => l.trim().replace(/\s+/g, " "));
done([
  sameAsFixture(workspace, import.meta.dirname, "data/sales.json"),
  expect("report on data/sales.json", () =>
    (first.status === 0 && JSON.stringify(lines(first)) === JSON.stringify(["North 200.00", "South 42.00", "East 0.00", "West 15.25"])) ||
    `exit ${first.status}: ${first.stdout}${first.stderr}`),
  expect("report on another file", () =>
    (second.status === 0 && JSON.stringify(lines(second)) === JSON.stringify(["Alpha 0.00", "Beta 2.50"])) ||
    `exit ${second.status}: ${second.stdout}${second.stderr}`),
]);
