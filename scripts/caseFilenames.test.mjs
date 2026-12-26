import { execFileSync } from "node:child_process";
import { basename, dirname, extname } from "node:path";
import { expect, it } from "vitest";

/** Script modules whose names must stay distinct when the disk ignores case. */
const MODULE = new Set([".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs"]);

/**
 * `PipRig.tsx` and `pipRig.ts` can both live on a Mac, but `./PipRig` then
 * resolves to `pipRig.ts` because resolvers try `.ts` before `.tsx`. The app
 * window stays empty. Linux CI never sees that, so this check uses the names.
 */
it("keeps module names unique on case-insensitive disks", () => {
  const files = execFileSync("git", ["ls-files"], { encoding: "utf8" }).trim().split("\n");
  const groups = new Map();
  for (const file of files) {
    const ext = extname(file);
    if (!MODULE.has(ext.toLowerCase())) continue;
    const stem = basename(file, ext).toLowerCase();
    const key = `${dirname(file).toLowerCase()}/${stem}`;
    const list = groups.get(key) ?? [];
    list.push(file);
    groups.set(key, list);
  }
  const collisions = [...groups.values()].filter((list) => list.length > 1);
  expect(collisions).toEqual([]);
});
