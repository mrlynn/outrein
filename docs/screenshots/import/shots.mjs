/**
 * Import screens, light and dark, from the preview build.
 *   npx vite --port 5199
 *   node docs/screenshots/import/shots.mjs
 */
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const VIEWS = [
  ["import", "Drop the export here"],
  ["import-preview", "18 chats"],
  ["import-progress", "Watering the tomato bed"],
  ["import-done", "Open imported chats"],
  ["import-error", "does not look like a ChatGPT or Claude export"],
];

mkdirSync(here, { recursive: true });
const browser = await chromium.launch();
for (const scheme of ["light", "dark"]) {
  const ctx = await browser.newContext({ viewport: { width: 1180, height: 780 }, deviceScaleFactor: 2, colorScheme: scheme });
  const page = await ctx.newPage();
  for (const [v, ready] of VIEWS) {
    await page.goto(`${BASE}/?preview=1&scheme=${scheme}&shot=${v}#${v}`, { waitUntil: "networkidle" });
    await page.getByText(ready, { exact: false }).first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(800);
    await page.screenshot({ path: join(here, `${v}-${scheme}.png`) });
    console.log(`${v}-${scheme}`);
  }
  await ctx.close();
}
await browser.close();
