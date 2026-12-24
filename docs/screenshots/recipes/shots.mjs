/**
 * Recipe share screens, light and dark, from the preview build.
 *   npx vite --port 5199
 *   node docs/screenshots/recipes/shots.mjs
 */
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const VIEWS = [
  ["recipe-export-menu", "export-menu", "Export recipe…"],
  ["recipe-import-preview", "import-preview", "Add to my recipes"],
  ["recipe-import-collision", "import-collision", "Keep both"],
  ["recipe-shared", "shared", "Weekly review"],
  ["recipe-shared-import", "shared-import", "Add to my recipes"],
  ["recipe-share-sheet", "share-sheet", "Share to gallery"],
];

mkdirSync(here, { recursive: true });
const browser = await chromium.launch();
for (const scheme of ["light", "dark"]) {
  const ctx = await browser.newContext({ viewport: { width: 1180, height: 780 }, deviceScaleFactor: 2, colorScheme: scheme });
  const page = await ctx.newPage();
  for (const [hash, file, ready] of VIEWS) {
    await page.goto(`${BASE}/?preview=1&scheme=${scheme}&shot=${hash}#${hash}`, { waitUntil: "networkidle" });
    await page.getByText(ready, { exact: false }).first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(800);
    await page.screenshot({ path: join(here, `${file}-${scheme}.png`) });
    console.log(`${file}-${scheme}`);
  }
  await ctx.close();
}
await browser.close();
