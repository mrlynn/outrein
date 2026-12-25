/**
 * Records the demo movie from the app's preview build, frame by frame.
 *
 *   npx vite --port 5199          (in the repo root)
 *   node site/scripts/demo/record.cjs <out-dir> [scheme]
 *   bash site/scripts/demo/encode.sh <out-dir>
 *
 * Time is stepped, not waited on: CSS animations (Pip) are paused and set to the
 * frame's time, and the living plate reads window.__ohPlateClock. So the movie is
 * smooth however slow the machine is.
 */
const { chromium } = require("playwright");
const fs = require("node:fs");
const path = require("node:path");

const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const FPS = 30;
const XFADE = 0.5;

(async () => {
  const { SCENES, SCENE_SECONDS } = await import(path.join(__dirname, "scenes.mjs"));
  const out = process.argv[2] ?? "/tmp/demo";
  const scheme = process.argv[3] ?? "light";
  const only = process.env.SCENE ? +process.env.SCENE : null;
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 4 / 3, colorScheme: scheme });
  await ctx.addInitScript(() => {
    window.__t = 0;
    window.__ohPlateClock = () => window.__t;
  });
  const page = await ctx.newPage();
  const frames = Math.round((SCENE_SECONDS + XFADE) * FPS);
  let start = 0;
  let clock = 0;
  let base0 = 0;
  for (let i = 0; i < SCENES.length; i++) {
    const s = SCENES[i];
    if (only !== null && only !== i) continue;
    const dir = path.join(out, String(i).padStart(2, "0"));
    fs.mkdirSync(dir, { recursive: true });
    // A scene marked `continues` carries on in the same page, so the plate isn't cut in twice.
    const fresh = !s.continues || only !== null;
    if (fresh) {
      const extra = s.query ? `&${s.query}` : "";
      await page.goto(`${BASE}/?preview=1&scheme=${scheme}&s=${i}${extra}#${s.view}`);
      await page.evaluate(() => (window.__t = performance.now()));
      const slow = s.view === "home" || s.view === "journal" || s.view.startsWith("welcome") || s.view.startsWith("listen") || s.view === "activity" || s.view === "recipe-builder-filled";
      await page.waitForTimeout(slow ? 2500 : 1500);
      clock = 0;
    } else clock -= XFADE * 1000;
    await page.evaluate(({ caption }) => {
      document.getElementById("demo-caption")?.remove();
      const el = document.createElement("div");
      el.id = "demo-caption";
      el.textContent = caption;
      Object.assign(el.style, {
        position: "fixed", left: "50%", bottom: "26px", transform: "translateX(-50%)", zIndex: 99999,
        font: "600 19px/1 -apple-system, 'SF Pro Text', 'Inter', sans-serif", letterSpacing: "-0.005em",
        padding: "13px 22px", borderRadius: "999px", color: "#fff",
        background: "rgba(6, 42, 34, 0.88)", boxShadow: "0 10px 30px rgba(0,0,0,.25)", opacity: "0", pointerEvents: "none",
        backdropFilter: "blur(8px)",
      });
      document.body.appendChild(el);
    }, s);
    const base = fresh ? await page.evaluate(() => window.__t) : base0;
    base0 = base;
    let typed = 0;
    if (s.type) await page.locator("textarea").first().click();
    for (let f = 0; f < frames; f++) {
      const t = f / FPS;
      await page.evaluate(({ ms, base, t, dur }) => {
        window.__t = base + ms;
        for (const a of document.getAnimations()) {
          a.pause();
          a.currentTime = ms;
        }
        const k = Math.min(1, Math.max(0, (t - 0.5) / 0.4)) * Math.min(1, Math.max(0, (dur - 0.4 - t) / 0.4));
        const c = document.getElementById("demo-caption");
        if (c) {
          c.style.opacity = String(k);
          c.style.transform = `translateX(-50%) translateY(${(1 - k) * 8}px)`;
        }
      }, { ms: clock + f * (1000 / FPS), base, t, dur: SCENE_SECONDS + XFADE });
      if (s.type) {
        const want = Math.max(0, Math.min(s.type.length, Math.floor((t - 0.9) * 22)));
        if (want > typed) {
          await page.keyboard.type(s.type.slice(typed, want));
          typed = want;
        }
      }
      await page.screenshot({ path: path.join(dir, `f${String(f).padStart(4, "0")}.jpg`), type: "jpeg", quality: 88 });
    }
    clock += frames * (1000 / FPS);
    console.log(`scene ${i} ${s.view}: ${frames} frames`);
    start += SCENE_SECONDS;
  }
  await browser.close();
})();
