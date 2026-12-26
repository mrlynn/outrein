import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const dir = join(root, "src/art/feathers");

function digest(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

it("keeps the checked-in feather plates in step with the manifest", () => {
  const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  expect(manifest.seed).toBe(19);
  expect(manifest.scale).toBe(2);
  for (const [name, hash] of Object.entries(manifest.files)) {
    expect(digest(join(dir, name)), name).toBe(hash);
  }
});

it("draws the same feathers twice from the same seed", () => {
  const out = execFileSync("python3", ["scripts/art/feathers.py", "--check"], {
    cwd: root,
    encoding: "utf8",
    timeout: 120_000,
  });
  expect(out).toContain("deterministic");
}, 120_000);
