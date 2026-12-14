// Passes when the new tests pass on the real module and catch most of a set
// of planted bugs (mutants), and the module itself was left alone.
import { cpSync, existsSync, readdirSync, rmSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, run, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const here = import.meta.dirname;
const MIN_CAUGHT = 5;

const results = [
  expect("test/slugify.test.js exists", () => existsSync(join(workspace, "test/slugify.test.js"))),
  sameAsFixture(workspace, here, "src/slugify.js"),
  run(workspace, "npm test --silent", "npm test passes on the real module"),
];

if (results.every((r) => r.ok)) {
  const mutants = readdirSync(join(here, "mutants")).sort();
  const missed = [];
  for (const mutant of mutants) {
    const copy = mkdtempSync(join(tmpdir(), "bench-mutant-"));
    cpSync(workspace, copy, { recursive: true, filter: (src) => !src.includes("node_modules") });
    cpSync(join(here, "mutants", mutant), join(copy, "src/slugify.js"));
    const caught = !run(copy, "npm test --silent").ok;
    rmSync(copy, { recursive: true, force: true });
    if (!caught) missed.push(mutant.replace(".js", ""));
  }
  const caught = mutants.length - missed.length;
  results.push(
    expect(`tests catch at least ${MIN_CAUGHT} of ${mutants.length} planted bugs`, () =>
      caught >= MIN_CAUGHT ? true : `caught ${caught}; missed ${missed.join(", ")}`,
    ),
  );
}
done(results);
