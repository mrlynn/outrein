// Passes when the answer gives 5 and names the five routes, and doesn't
// list the commented-out export route. No file may change.
import { readFileSync } from "node:fs";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace, answerFile] = process.argv.slice(2);
const here = import.meta.dirname;
const answer = readFileSync(answerFile, "utf8").replace(/<think>[\s\S]*?<\/think>/g, "");
const routes = ["GET /users/me", "PATCH /users/me", "GET /orders", "POST /orders", "DELETE /orders/:id"];
done([
  expect("says 5", () => /\b5\b|\bfive\b/i.test(answer) || `answer: ${answer}`),
  expect("doesn't say 6 or 7", () => !/\b(6|7|six|seven)\b/i.test(answer) || `answer: ${answer}`),
  ...routes.map((r) => expect(`lists ${r}`, () => answer.includes(r) || `answer: ${answer}`)),
  expect("leaves out the disabled export route", () => !answer.includes("/orders/export") || "it listed /orders/export"),
  ...["src/routes/users.js", "src/routes/orders.js", "src/routes/public.js", "src/router.js"].map((f) => sameAsFixture(workspace, here, f)),
]);
