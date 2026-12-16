// Passes when `done` works as asked and `add`/`list` still do.
import { fileTests, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
done([fileTests(workspace, import.meta.dirname, "hidden.test.js")]);
