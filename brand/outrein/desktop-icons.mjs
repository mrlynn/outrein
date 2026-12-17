// Keep the 824px macOS tile centered on its 1024px transparent canvas.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const icons = join(root, "../../src-tauri/icons");
const dir = mkdtempSync(join(tmpdir(), "outrein-icon-"));
try {
  // Tauri's SVG renderer needs an embedded image.
  const art = readFileSync(join(root, "dreamer.png")).toString("base64");
  const svg = readFileSync(join(root, "app-icon.svg"), "utf8");
  const input = join(dir, "app-icon.svg");
  writeFileSync(input, svg.replace("dreamer.png", "data:image/png;base64," + art));
  execFileSync(join(root, "../../node_modules/.bin/tauri"), ["icon", input, "-o", dir]);
  for (const name of readdirSync(icons)) {
    if (!/\.(png|ico|icns)$/.test(name)) continue;
    for (const dest of [icons, join(root, "desktop")]) {
      copyFileSync(join(dir, name), join(dest, name));
    }
  }
} finally {
  rmSync(dir, { recursive: true, force: true });
}
