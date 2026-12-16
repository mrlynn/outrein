/**
 * Takes the app screenshots the docs use, light and dark, from the app's preview
 * build (src/preview.tsx), and writes them to public/shots as WebP.
 *
 *   npx vite --port 5199                       (in the repo root)
 *   node site/scripts/docs/shots.cjs [view…]   (needs ffmpeg for WebP)
 *
 * Each view is loaded fresh with its own query string, because the preview reads
 * the hash only when the page loads.
 */
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const OUT = path.join(__dirname, "..", "..", "public", "shots");
// Views the docs show. The marketing page's shots (home, agent-run, …) are taken with the demo.
const VIEWS = [
  "welcome", "settings", "memory", "sleep-settings", "explore", "fingerprint", "lineage", "board", "lab-score",
  "releases", "quick-check", "plan", "slash", "remember", "goal-dialog", "hooks", "subagents", "computer-use",
  "computer-see", "new-project", "project-desk", "project-wiki", "project-runs", "journal-logbook", "skills",
  "plugins", "plugin-market", "sleep", "go-to-sleep", "quick-ask", "runs-fork",
];
const SLOW = new Set(["welcome", "sleep", "journal-logbook"]);

(async () => {
  const views = process.argv.length > 2 ? process.argv.slice(2) : VIEWS;
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "oh-shots-"));
  const browser = await chromium.launch();
  for (const scheme of ["light", "dark"]) {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 5 / 3, colorScheme: scheme });
    const page = await ctx.newPage();
    for (const v of views) {
      await page.goto(`${BASE}/?preview=1&scheme=${scheme}&view=${v}#${v}`);
      await page.waitForTimeout(SLOW.has(v) ? 3000 : 1500);
      const png = path.join(tmp, `${v}-${scheme}.png`);
      await page.screenshot({ path: png });
      execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", png, "-c:v", "libwebp", "-quality", "80", path.join(OUT, `${v}-${scheme}.webp`)]);
      console.log(`${v}-${scheme}`);
    }
    await ctx.close();
  }
  await browser.close();
})();
