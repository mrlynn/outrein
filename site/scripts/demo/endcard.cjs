/** The movie's last card: the Outrein lockup on paper, and where to get it. */
const { chromium } = require("playwright");
const fs = require("node:fs");
const path = require("node:path");
(async () => {
  const out = process.argv[2] ?? "/tmp/demo/end.png";
  const lockup = fs.readFileSync(path.join(__dirname, "../../../brand/outrein/lockup-light.svg"), "utf8");
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 4 / 3 });
  await p.setContent(`<!doctype html><body style="margin:0;height:100vh;display:grid;place-items:center;background:#f4f9f9;font-family:-apple-system,'SF Pro Text',Inter,sans-serif;color:#0f1d24">
    <div style="text-align:center">
      <div style="width:420px;margin:0 auto">${lockup.replace("<svg", '<svg style="width:100%;height:auto"')}</div>
      <div style="margin-top:34px;font-size:30px;font-weight:500;letter-spacing:-0.01em">Your own models, doing real work.</div>
      <div style="margin-top:14px;font-size:20px;color:#4b5e63">outrein.com · Download for Mac</div>
    </div></body>`);
  await p.screenshot({ path: out });
  await b.close();
})();
