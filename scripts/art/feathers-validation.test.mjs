import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { it } from "vitest";

it("validates pixels without weakening determinism or manifest integrity", () => {
  execFileSync("python3", ["scripts/art/feathers_validation_test.py"], {
    cwd: join(dirname(fileURLToPath(import.meta.url)), "../.."),
    encoding: "utf8",
  });
});
