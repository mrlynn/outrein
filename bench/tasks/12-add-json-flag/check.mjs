// Passes when --json prints the right object for a hidden input, in either
// argument order, and the plain output is byte-for-byte what it was.
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, done } from "../../lib/check.mjs";

const [workspace] = process.argv.slice(2);
const dir = mkdtempSync(join(tmpdir(), "stats-"));
const input = join(dir, "in.txt");
writeFileSync(input, "Zeta beta alpha.\nbeta Alpha zeta\nALPHA it's it's\n");
const run = (args) => spawnSync("node", [join(workspace, "stats.js"), ...args], { encoding: "utf8" });
const want = { lines: 3, words: 9, chars: 49, top: [["alpha", 3], ["beta", 2], ["it's", 2]] };
const parse = (out) => {
  try {
    return JSON.parse(out.stdout);
  } catch {
    return null;
  }
};
const same = (got) => JSON.stringify(got) === JSON.stringify(want) || `got ${JSON.stringify(got)}`;
done([
  expect("--json after the file", () => same(parse(run([input, "--json"])))),
  expect("--json before the file", () => same(parse(run(["--json", input])))),
  expect("plain output unchanged", () => {
    const got = run([input]).stdout;
    const plain = "lines: 3\nwords: 9\nchars: 49\ntop: alpha (3), beta (2), it's (2)\n";
    return got === plain || `got ${JSON.stringify(got)}`;
  }),
]);
