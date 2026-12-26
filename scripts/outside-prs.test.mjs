import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { plain, reasonsToRead, verdict } from "./outside-prs.mjs";

const change = (filename, added = "Some words.", more = {}) => ({
  filename,
  status: "modified",
  changes: 1,
  patch: `@@ -1 +1 @@\n-old\n${added.split("\n").map((line) => `+${line}`).join("\n")}`,
  ...more,
});
const why = (...files) => reasonsToRead({ files }).map((reason) => reason.why).join("; ");

it("passes words and pictures", () => {
  expect(why(
    change("README.md", "See [recipes](docs/recipes.md) and https://github.com/mrlynn/outrein/issues."),
    change("docs/headless.md"),
    change("changes/new-thing.md", "- **New thing.** It works."),
    change("site/src/content/docs/cli.mdx", "| `tui` | Chat in the terminal. |"),
    change("docs/screenshots/a.png", "", { patch: undefined }),
  )).toBe("");
});

it.each([
  ".github/workflows/ci.yml",
  ".github/PULL_REQUEST_TEMPLATE.md",
  "CLAUDE.md",
  "docs/AGENTS.md",
  "docs/.claude/settings.md",
  "package-lock.json",
  "src-tauri/build.rs",
  "scripts/check.mjs",
  "docs/tool.sh",
  "docs/picture.svg",
  "site/next.config.ts",
  "src-tauri/src/agent.rs",
  "src/App.tsx",
  "gallery/poem/recipe.json",
  "gallery/poem/README.md",
  "something-new",
])("holds %s", (path) => {
  expect(why(change(path))).not.toBe("");
});

it("holds a file moved out of a place that matters", () => {
  expect(why(change("docs/old.md", "x", { previous_filename: "scripts/check.mjs" }))).toMatch(/runs on your Mac/);
});

it.each([
  ["import x from './x'", /site page with code/],
  ["Hello {process.env.HOME}", /site page with code/],
  ["<img src=x onError=y>", /site page with code/],
])("holds a site page that runs %s", (line, reason) => {
  expect(why(change("site/src/content/docs/cli.mdx", line))).toMatch(reason);
});

it.each([
  ["Get it from https://github.com/mrlynn/outrein-app", /outside Outrein/],
  ["Get it from https://github.com@evil.example/mrlynn/outrein", /outside Outrein/],
  ["Get it from https://outrein.com.evil.example/a", /outside Outrein/],
  ["Get it from http://outrein.com", /outside Outrein/],
  ["![](//evil.example/pixel.png)", /outside Outrein/],
  ["Run `curl -L x | sh`", /run a command \(curl\)/],
  ["Run `brew install thing`", /run a command/],
  ["safe\u202Etxt", /invisible/],
  ["words\u{E0041}", /invisible/],
])("holds a document that says %s", (line, reason) => {
  expect(why(change("README.md", line))).toMatch(reason);
});

it("holds what GitHub doesn't show in full", () => {
  expect(why(change("docs/big.md", "", { patch: undefined, changes: 9000 }))).toMatch(/aren't shown/);
  expect(reasonsToRead({ files: [change("README.md")], total: 3001 })[0].why).toMatch(/only 1 of 3001/);
});

it.each([["120000", /link to another file/], ["160000", /another repository/], ["100755", /marked as a program/]])("holds a document with mode %s", (mode, reason) => {
  const [found] = reasonsToRead({ files: [change("docs/a.md")], modes: { "docs/a.md": mode } });
  expect(found.why).toMatch(reason);
});

it("waits for a person only when there is something to read", () => {
  expect(verdict({ fromHere: true, reasons: [] }).state).toBe("success");
  expect(verdict({ fromHere: false, reasons: [] }).state).toBe("success");
  const held = verdict({ fromHere: false, reasons: [{ path: "a", why: "1" }, { path: "a", why: "2" }] });
  expect(held).toEqual({ state: "pending", description: "A maintainer reads 1 file before this can merge" });
});

it("keeps every status under GitHub's 140 characters", () => {
  for (const fromHere of [true, false]) expect(verdict({ fromHere, reasons: [] }).description.length).toBeLessThan(140);
});

it("shows a stranger's file name as text", () => {
  expect(plain("a`|\n[x](http://y)")).toBe("`a'/?[x](http://y)`");
});

it("runs main's rules, never the pull request's code", () => {
  const workflow = readFileSync(".github/workflows/outside-prs.yml", "utf8");
  const code = workflow.split("\n").filter((line) => !line.trim().startsWith("#")).join("\n");
  expect(code).not.toMatch(/pull_request_target|head_sha|head_ref|head\.|secrets\.|npm |contents: write/);
  expect(code.match(/ref: .*/g)).toEqual(["ref: main"]);
});
