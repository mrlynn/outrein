// Passes when computeTotal replaced calcTotal everywhere except one
// deprecated alias in src/total.js, calcTotalWithTax kept its name, and the
// tests (visible and hidden) pass.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, fileTests, run, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const read = (f) => {
  try {
    return readFileSync(join(workspace, f), "utf8");
  } catch {
    return "";
  }
};
const files = ["src/total.js", "src/cart.js", "src/receipt.js", "test/total.test.js", "README.md"];
const old = /\bcalcTotal\b/g;
done([
  run(workspace, "npm test --silent", "npm test"),
  fileTests(workspace, import.meta.dirname, "hidden.test.js"),
  ...files
    .filter((f) => f !== "src/total.js")
    .map((f) => expect(`${f} uses computeTotal only`, () => (!old.test(read(f)) && read(f).includes("computeTotal")) || `${f} still says calcTotal or never says computeTotal`)),
  expect("src/total.js keeps calcTotal only as the alias", () => {
    const src = read("src/total.js");
    const uses = src.match(old) ?? [];
    if (!/@deprecated/.test(src)) return "no @deprecated comment";
    return uses.length <= 2 || `calcTotal appears ${uses.length} times`;
  }),
  expect("calcTotalWithTax kept its name", () => read("src/total.js").includes("calcTotalWithTax") || "it was renamed"),
]);
