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
  for (const [name, screen, title, height, width = 1280] of [
    ["roost", "roost-others", "Six things need you", 1660],
    ["connections", "roost-connections", "Connections", 1250],
    ["board", "roost-board", "Three cards need you", 900, 1440],
    ["card", "roost-card", "New database layout", 860],
    ["own", "roost-own", "Share a garden plan by link", 900],
    ["start", "roost-start", "Start Claude Code?", 900],
    ["codex", "roost-codex", "Start Codex?", 900],
    ["proof", "roost-proof", "Faster search", 1130],
    ["ask", "what-needs-me", "What needs me", 860],
    ["answer", "roost-answer", "Three things need you", 980],
  ]) {
    const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2, colorScheme: scheme });
    await page.goto(`${BASE}/?preview=1&scheme=${scheme}#${screen}`);
    await page.getByRole("heading", { name: title }).waitFor({ timeout: 15000 });
    await page.waitForTimeout(1400);
    const png = join(here, `${name}-${scheme}.png`);
    await page.screenshot({ path: png });
    execFileSync("python3", ["-c", "import sys; from PIL import Image; Image.open(sys.argv[1]).save(sys.argv[1][:-3] + 'webp', quality=86)", png]);
    rmSync(png);
    await page.close();
  }
}
await browser.close();
