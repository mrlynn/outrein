/**
 * First-run screens, light and dark, from the preview build.
 *   npx vite --port 5199
 *   node docs/screenshots/first-run/shots.mjs
 */
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const VIEWS = [
  ["welcome-empty", "Qwen3.5 9B"],
  ["welcome-auto", "already on its way"],
  ["welcome", "Use what you already have"],
  ["welcome-choose", "Sized for this Mac"],
  ["welcome-download", "Downloading Qwen3.5 9B"],
  ["welcome-fail-network", "No network"],
  ["welcome-fail-disk", "Not enough free disk"],
  ["welcome-fail-interrupted", "Download interrupted"],
  ["welcome-fail-engine", "The built-in engine didn't start"],
  ["welcome-chat", "Try one of these"],
  ["welcome-setup", "Set up later"],
];

mkdirSync(here, { recursive: true });
const browser = await chromium.launch();
for (const scheme of ["light", "dark"]) {
  const ctx = await browser.newContext({ viewport: { width: 1180, height: 780 }, deviceScaleFactor: 2, colorScheme: scheme });
  const page = await ctx.newPage();
  for (const [v, ready] of VIEWS) {
    // A hash-only change does not remount the preview, so give each shot its own query.
    await page.goto(`${BASE}/?preview=1&scheme=${scheme}&shot=${v}#${v}`, { waitUntil: "networkidle" });
    await page.getByText(ready, { exact: false }).first().waitFor({ timeout: 15000 });
    await page.waitForTimeout(2000);
    await page.screenshot({ path: join(here, `${v}-${scheme}.png`) });
    console.log(`${v}-${scheme}`);
  }
  await ctx.close();
}
await browser.close();
