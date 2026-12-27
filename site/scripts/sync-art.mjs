/**
 * The site draws with the app's own art: the living plate (land.ts, Panorama.tsx),
 * the Outrein mark and Pip. Rather than keep a second copy that drifts, this copies
 * them from ../src/art into src/art (git-ignored) before every dev, build and
 * typecheck. Vercel clones the whole repository, so ../src is there at build time.
 *
 * Two files differ on the web:
 *  - plates.ts asks Tauri about Low Power Mode; the site's version (plates.web.ts)
 *    only follows the visitor's "living plates" choice.
 *  - brand SVGs are copied into public/brand so pages can link them.
 */
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const site = join(here, "..");
const app = join(site, "..");
const from = join(app, "src", "art");
const to = join(site, "src", "art");

const FILES = ["OutreinStory.tsx", "story.css", "pip/pen.png", "engrave.ts", "land.ts", "landDetail.ts", "landCache.ts", "land.worker.ts", "raster.ts", "Panorama.tsx", "Logo.tsx", "pipMark.ts", "pip/Pip.tsx", "pip/PipInk.tsx", "pip/PipRig.tsx", "pip/pip.css", "pip/pip.png", "pip/engraved.css", "pip/engraved.png", "pip/pipEyes.ts", "pip/pipRigMath.ts", "pip/pipRigHub.ts", "pip/pipEnv.ts", "pip/pipRig.css", "pip/pipMoods.ts", "pip/pipLayerMotion.ts", "pip/assistantEyes.ts", "pip/scenes.png", "PipScene.tsx", "pipScene.css", "assistants.css", "pip/layers/head.png", "pip/layers/body.png", "pip/layers/wing.png", "pip/layers/tail.png", "pip/layers/feet.png", "pip/layers/head-live.png", "pip/layers/body-live.png", "pip/layers/wing-live.png", "pip/layers/tail-live.png", "pip/layers/feet-live.png", "pip/layers/body-fill.png", "pip/layers/wing-fill.png", "pip/layers/tail-fill.png", "pip/layers/head-fill.png", "pip/layers/frame0.png", "pip/layers/rest.png"];
const BANNER = "// Copied from ../src/art by site/scripts/sync-art.mjs. Edit the app's copy, not this one.\n";

rmSync(to, { recursive: true, force: true });
mkdirSync(join(to, "pip", "layers"), { recursive: true });
mkdirSync(join(to, "feathers"), { recursive: true });
for (const f of FILES) {
  const src = join(from, f);
  const dst = join(to, f);
  if (/\.(ts|tsx)$/.test(f)) {
    let text = readFileSync(src, "utf8");
    // Components with hooks run in the browser only.
    if (f.endsWith(".tsx") && f !== "Logo.tsx") text = `"use client";\n${text}`;
    writeFileSync(dst, (f.endsWith(".tsx") ? "" : BANNER) + text);
  } else cpSync(src, dst);
}
for (const f of readdirSync(join(from, "feathers"))) {
  if (f.endsWith(".png") || f.endsWith(".json")) cpSync(join(from, "feathers", f), join(to, "feathers", f));
}
writeFileSync(join(to, "plates.ts"), BANNER + readFileSync(join(here, "plates.web.ts"), "utf8"));

const brand = join(site, "public", "brand");
mkdirSync(brand, { recursive: true });
for (const f of ["mark-current.svg", "mark-emerald.svg", "mark-ivory.svg", "lockup-light.svg", "lockup-dark.svg", "tile.svg", "tile-180.png", "tile-512.png", "favicon.ico"]) {
  cpSync(join(app, "brand", "outrein", f), join(brand, f));
}
console.log(`sync-art: copied ${FILES.length} art files and the Outrein brand into site/`);
