/** Open Graph image: the lockup, the three promises, and the engraved land. */
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

(async () => {
  const lockup = fs.readFileSync(path.join(__dirname, "../../brand/outrein/lockup-light.svg"), "utf8");
  const shot = path.join(__dirname, "../public/shots/home-light.webp");
  const landPng = path.join(os.tmpdir(), "outrein-og-land.png");
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", shot, "-vf", "crop=iw:ih*0.42:0:ih*0.08", landPng]);
  const land = fs.readFileSync(landPng).toString("base64");
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
  await p.setContent(`<!doctype html><body style="margin:0;width:1200px;height:630px;background:#f4f9f9;font-family:-apple-system,'SF Pro Text',Inter,sans-serif;color:#0f1d24;position:relative;overflow:hidden">
    <img src="data:image/png;base64,${land}" style="position:absolute;left:0;top:0;width:1200px;height:300px;object-fit:cover;object-position:70% 20%" />
    <div style="position:absolute;left:0;right:0;top:210px;height:140px;background:linear-gradient(#f4f9f900,#f4f9f9)"></div>
    <div style="position:absolute;left:72px;right:72px;bottom:68px">
      <div style="width:240px">${lockup.replace("<svg", '<svg style="width:100%;height:auto"')}</div>
      <div style="margin-top:26px;font-size:54px;font-weight:500;letter-spacing:-0.03em;line-height:1.05">Private. Free. Gets smarter.</div>
      <div style="margin-top:14px;font-size:24px;color:#4b5e63">A Mac app for open models. Everything stays here.</div>
    </div>
  </body>`);
  await p.waitForTimeout(400);
  await p.screenshot({ path: path.join(__dirname, "../public/og.png") });
  await b.close();
})();
