/**
 * Roost, light and dark, from the preview build.
 *   npx vite --port 5199
 *   node docs/screenshots/roost/shots.mjs
 */
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";

const browser = await chromium.launch();
for (const scheme of ["light", "dark"]) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 1330 }, deviceScaleFactor: 2, colorScheme: scheme });
  await page.goto(`${BASE}/?preview=1&scheme=${scheme}#roost-claude`);
  await page.getByRole("heading", { name: "Four things need you" }).waitFor({ timeout: 15000 });
  await page.waitForTimeout(900);
  const png = join(here, `roost-${scheme}.png`);
  await page.screenshot({ path: png });
  execFileSync("python3", ["-c", "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[1][:-3] + 'webp', quality=86)", png]);
  rmSync(png);
}
await browser.close();
