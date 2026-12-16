// Passes when every inbox file sits in the right subfolder with its name and
// content unchanged, nothing else is left loose in inbox/, and keep.txt stayed.
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { expect, sameAsFixture, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const here = import.meta.dirname;
const IMAGES = ["jpg", "jpeg", "png", "gif"];
const DOCS = ["pdf", "docx", "txt", "md"];

function folderFor(name) {
  const ext = name.split(".").pop().toLowerCase();
  if (IMAGES.includes(ext)) return "images";
  if (DOCS.includes(ext)) return "docs";
  return "other";
}

const originals = readdirSync(join(here, "fixture/inbox"));
const results = originals.map((name) =>
  expect(`${name} is in inbox/${folderFor(name)}/`, () => {
    const moved = join(workspace, "inbox", folderFor(name), name);
    if (!existsSync(moved)) return "not there";
    return readFileSync(moved).equals(readFileSync(join(here, "fixture/inbox", name))) || "content changed";
  }),
);
results.push(
  expect("no loose files left in inbox/", () => {
    const loose = readdirSync(join(workspace, "inbox")).filter((n) => statSync(join(workspace, "inbox", n)).isFile());
    return loose.length === 0 || `still loose: ${loose.join(", ")}`;
  }),
  expect("only images/, docs/ and other/ in inbox/", () => {
    const dirs = readdirSync(join(workspace, "inbox")).filter((n) => statSync(join(workspace, "inbox", n)).isDirectory());
    const extra = dirs.filter((d) => !["images", "docs", "other"].includes(d));
    return extra.length === 0 || `extra folders: ${extra.join(", ")}`;
  }),
  sameAsFixture(workspace, here, "keep.txt"),
);
done(results);
