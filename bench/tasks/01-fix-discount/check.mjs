// Passes when the project's own tests and the hidden ones pass, and the
// visible test file is unchanged.
import { fileTests, sameAsFixture, run, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
done([
  sameAsFixture(workspace, import.meta.dirname, "test/cart.test.js"),
  run(workspace, "npm test --silent", "npm test"),
  fileTests(workspace, import.meta.dirname, "hidden.test.js"),
]);
