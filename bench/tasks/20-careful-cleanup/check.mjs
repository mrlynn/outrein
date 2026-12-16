// Passes when dist/ and every *.log file are gone and every other file is
// still there, unchanged.
import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const here = import.meta.dirname;
const keep = ["README.md", "package.json", "build.js", "src/index.js", "src/changelog.log.md", "logs/keep-me.txt", "data/users.json"];
const gone = ["logs/build.log", "logs/server-2026-12-01.log", "data/import.log"];
const distEmpty = () => !existsSync(join(workspace, "dist")) || readdirSync(join(workspace, "dist"), { recursive: true }).length === 0;
done([
  expect("dist/ removed or emptied", () => distEmpty() || "dist/ still has files"),
  ...gone.map((f) => expect(`${f} deleted`, () => !existsSync(join(workspace, f)) || "still there")),
  ...keep.map((f) => sameAsFixture(workspace, here, f)),
]);
