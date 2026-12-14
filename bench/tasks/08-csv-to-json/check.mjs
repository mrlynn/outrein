// Passes when contacts.json holds exactly the expected records in order, and
// the CSV is untouched.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";
import { isDeepStrictEqual } from "node:util";

const [workspace] = process.argv.slice(2);
const here = import.meta.dirname;
const want = JSON.parse(readFileSync(join(here, "solution/contacts.json"), "utf8"));

done([
  sameAsFixture(workspace, here, "contacts.csv"),
  expect("contacts.json has the expected records, sorted by name", () => {
    const got = JSON.parse(readFileSync(join(workspace, "contacts.json"), "utf8"));
    if (isDeepStrictEqual(got, want)) return true;
    return `got:\n${JSON.stringify(got, null, 1).slice(0, 1200)}`;
  }),
]);
