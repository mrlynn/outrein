// Passes when the answer gives 5 and names the five routes, and doesn't
// count the commented-out export route. Saying why it was left out is fine.
// No file may change.
import { readFileSync } from "node:fs";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace, answerFile] = process.argv.slice(2);
const here = import.meta.dirname;
const answer = readFileSync(answerFile, "utf8").replace(/<think>[\s\S]*?<\/think>/g, "");
// "orders.js:6" is a place in the code, not a count.
const counts = answer.replace(/\.js:\d+(-\d+)?/g, ".js");
const leftOut = /comment|disabled|exclu|isn't (registered|active)|not (registered|active|counted|included)/i;
const exportLines = answer.split("\n").filter((line) => line.includes("/orders/export"));
const routes = ["GET /users/me", "PATCH /users/me", "GET /orders", "POST /orders", "DELETE /orders/:id"];
done([
  expect("says 5", () => /\b5\b|\bfive\b/i.test(answer) || `answer: ${answer}`),
  expect("doesn't say 6 or 7", () => !/\b(6|7|six|seven)\b/i.test(counts) || `answer: ${answer}`),
  ...routes.map((r) => expect(`lists ${r}`, () => answer.includes(r) || `answer: ${answer}`)),
  expect("leaves out the disabled export route", () => exportLines.every((line) => leftOut.test(line)) || "it listed /orders/export"),
  ...["src/routes/users.js", "src/routes/orders.js", "src/routes/public.js", "src/router.js"].map((f) => sameAsFixture(workspace, here, f)),
]);
