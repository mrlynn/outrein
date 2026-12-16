// Passes when README.md keeps its intro, has a Usage section that names
// every command and option, and gives the three exit codes.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
let readme = "";
try {
  readme = readFileSync(join(workspace, "README.md"), "utf8");
} catch {}
const usage = readme.split(/^##\s+Usage\s*$/m)[1] ?? "";
done([
  sameAsFixture(workspace, import.meta.dirname, "cli.js"),
  expect("keeps the intro", () => readme.includes("A tiny command-line notebook.") || "intro gone"),
  expect("has a ## Usage section", () => usage.length > 0 || "no '## Usage' heading"),
  ...["add", "search", "export", "clear", "--tag", "--format", "--yes", "csv"].map((w) =>
    expect(`Usage mentions ${w}`, () => usage.includes(w) || `missing ${w}`),
  ),
  expect("gives exit codes 0, 1 and 2", () => {
    const codes = usage.toLowerCase();
    return (/exit/.test(codes) && /\b1\b/.test(usage) && /\b2\b/.test(usage) && /\b0\b/.test(usage)) || "exit codes 0/1/2 not all given";
  }),
  expect("search's exit 1 means no match", () => /(1[^\n]{0,80}(no match|nothing|no notes|finds no|not found))|((no match|nothing|no notes|finds no|not found)[^\n]{0,80}\b1\b)/i.test(usage) || "doesn't say exit 1 means search found nothing"),
]);
