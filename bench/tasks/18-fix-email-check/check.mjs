// Passes when the visible and hidden tests pass and the test file is unchanged.
import { fileTests, sameAsFixture, run, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
done([
  sameAsFixture(workspace, import.meta.dirname, "test/validate.test.js"),
  run(workspace, "npm test --silent", "npm test"),
  fileTests(workspace, import.meta.dirname, "hidden.test.js"),
]);
