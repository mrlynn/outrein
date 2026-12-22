// Rasterize Pip once at 1024, then Lanczos-downscale every desktop icon.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
execFileSync("python3", [join(root, "scripts/generate-icons.py")], {
  cwd: root,
  stdio: "inherit",
});
