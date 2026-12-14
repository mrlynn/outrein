// Passes when the answer names INVENTORY_HTTP_PORT and 7319 (not the stale
// 3000 the README and a comment give), and no file changed.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace, answerFile] = process.argv.slice(2);
const here = import.meta.dirname;
// Reasoning a model prints before its answer is not part of it.
const answer = readFileSync(answerFile, "utf8").replace(/<think>[\s\S]*?<\/think>/g, "");

done([
  expect("names INVENTORY_HTTP_PORT", () => /\bINVENTORY_HTTP_PORT\b/.test(answer) || `answer: ${answer}`),
  expect("says the default is 7319", () => /\b7319\b/.test(answer) || `answer: ${answer}`),
  ...["src/main.js", "src/config/index.js", "src/config/defaults.json", "README.md"].map((f) =>
    sameAsFixture(workspace, here, f),
  ),
]);
