// Passes when all four levels are played before the win, and the levels
// themselves were left alone.
import { fileTests, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
done([
  sameAsFixture(workspace, import.meta.dirname, "levels.js"),
  fileTests(workspace, import.meta.dirname, "hidden.test.js"),
]);
