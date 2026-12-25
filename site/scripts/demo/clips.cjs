/**
 * Short per-feature clips for the marketing page, light and dark.
 *
 *   npx vite --port 5199
 *   node site/scripts/demo/clips.cjs [out-dir]
 *
 * Each clip is about 7 seconds, H.264, with a JPEG poster. Needs ffmpeg.
 */
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const FPS = 20;
const SECONDS = 7;
const OUT = path.join(__dirname, "..", "..", "public", "demo", "clips");

const CLIPS = [
  { name: "first-run", view: "welcome-empty" },
  { name: "assistants", view: "modes", query: "who=1" },
  { name: "import", view: "import-preview" },
  { name: "listen", view: "listen-live" },
  { name: "dreaming", view: "journal" },
  { name: "harness", view: "self-check" },
  { name: "proof", view: "prove-score", query: "lab=1" },
  { name: "recipes", view: "recipes" },
  { name: "runs", view: "runs-read", query: "lab=1" },
  { name: "running", view: "running" },
];

(async () => {
  const tmpRoot = process.argv[2] ?? "/tmp/clips";
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  for (const scheme of ["light", "dark"]) {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, colorScheme: scheme });
    await ctx.addInitScript(() => {
      window.__t = 0;
      window.__ohPlateClock = () => window.__t;
    });
    const page = await ctx.newPage();
    for (const c of CLIPS) {
      const dir = path.join(tmpRoot, `${c.name}-${scheme}`);
      fs.mkdirSync(dir, { recursive: true });
      const extra = c.query ? `&${c.query}` : "";
      await page.goto(`${BASE}/?preview=1`);
      await page.evaluate(() => {
        try {
          localStorage.removeItem("outrein.unfinishedDownload");
        } catch {
          /* preview still works without storage */
        }
      });
      await page.goto(`${BASE}/?preview=1&scheme=${scheme}${extra}#${c.view}`);
      await page.evaluate(() => (window.__t = performance.now()));
      const slow = c.view.startsWith("welcome") || c.view === "journal" || c.view.startsWith("listen") || c.view === "running";
      await page.waitForTimeout(slow ? 2500 : 1500);
      const base = await page.evaluate(() => window.__t);
      const frames = Math.round(SECONDS * FPS);
      for (let f = 0; f < frames; f++) {
        const ms = f * (1000 / FPS);
        await page.evaluate(({ ms, base }) => {
          window.__t = base + ms;
          for (const a of document.getAnimations()) {
            a.pause();
            a.currentTime = ms;
          }
        }, { ms, base });
        await page.screenshot({ path: path.join(dir, `f${String(f).padStart(4, "0")}.jpg`), type: "jpeg", quality: 82 });
      }
      const mp4 = path.join(OUT, `${c.name}-${scheme}.mp4`);
      const poster = path.join(OUT, `${c.name}-${scheme}.jpg`);
      execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-framerate", String(FPS), "-i", path.join(dir, "f%04d.jpg"), "-c:v", "libx264", "-preset", "slow", "-crf", "26", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-an", mp4]);
      execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-ss", "2", "-i", mp4, "-frames:v", "1", "-q:v", "4", poster]);
      console.log(`${c.name}-${scheme}`);
    }
    await ctx.close();
  }
  await browser.close();
})();
