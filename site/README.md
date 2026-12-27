# outrein.com

The marketing site for Outrein, for outrein.com and outrein.ai. Next.js (App Router) and Material UI, in the app's engraved look.

## What's special

- **The hero is the app's living plate** (`src/art/land.ts`, `Panorama.tsx`), keeping **Philadelphia's** time of day, season and weather. Time and season come from the clock in `America/New_York`. Dawn, day, dusk and night follow sunrise and sunset. Weather is from [Open-Meteo](https://open-meteo.com) (no key, fetched from the browser and refreshed every 15 minutes). If that fails, the plate uses the app's seeded weather of the day. See `src/lib/philly.ts`. Visitors can try another time or weather under the plate.
- **One copy of the art.** `scripts/sync-art.mjs` copies the plate, the logo, Pip, the assistant scenes, the feather plates and the brand files from the app (`../src/art`, `../brand/outrein`) before every `dev`, `build` and `typecheck`. The copies are git-ignored, so edit the app's files. `plates.ts` is swapped for `scripts/plates.web.ts`, which has no Tauri.
- **Layered Pip in the hero.** The hero uses the app's cut Pip: the head follows a fine pointer, the body breathes, and a seeded wing ruffle now and then lets one feather drift down and fade. Touch devices keep the idle motion and skip pointer follow. Reduce Motion holds the drawing still.
- **Feathers.** `python3 scripts/art/feathers.py` cuts a primary, a covert, a tail feather, a curl of down and a quill pen from `scripts/art/feathers-reference.jpg`. Paper becomes alpha, with soft edges that keep the wispy barbs. Light and dark plates run those cuts through the same remap as PipInk. The files live in `src/art/feathers/`.
- **Pip, a study.** A field-guide plate lays Pip and the five feathers out as specimens. Each caption names a real capability: Memory, Tools, Assistants, Dreaming, and the adaptive harness.
- **Assistant field guide.** The four looks — reader, lens, glasses and garden — sit as journal, lab, search and memory entries. Only one bird's eyes animate at a time, the one hovered or the one in view.
- **Quill dividers and inked headlines.** Section breaks are a single engraved stroke that draws in once. Headlines ink in over about half a second. Both stay still under Reduce Motion. The words remain real text.
- **The nav mark is the app icon.** The header and footer show the real app icon beside the Outrein wordmark, the way a product page shows an app icon beside an app name. `scripts/generate-site-icons.py` builds the rasters from `../src-tauri/icons/1024x1024.png`. The link is named `Outrein home`; the image `alt` is empty. The large hero Pip is unchanged.
- **Screenshots** in `public/shots` are taken from the app's preview build, light and dark; the page shows the one that matches the visitor. The preview uses the same defaults as a new install, so Lab stays off unless a shot is of a Lab screen. `scripts/docs/shots.cjs` regenerates them, including Activity, Memory, What the model saw, Auto, Shared recipes, the recipe builder and recipe import.
- **The demo movie** (`public/demo/outrein-demo.mp4`) is recorded from the preview build too, frame by frame, so it's smooth on any machine:

  ```sh
  # in the repo root
  npm ci && npx vite --port 5199 &
  node site/scripts/demo/record.cjs /tmp/demo light   # scenes are in scripts/demo/scenes.mjs
  bash site/scripts/demo/encode.sh /tmp/demo          # needs ffmpeg
  ```

  Keep `CHAPTERS` in `src/components/Demo.tsx` in step with `scenes.mjs` (6 seconds a scene). Short feature clips for the home page come from `node site/scripts/demo/clips.cjs`.

## Run it

```sh
cd site
npm install
npm run dev        # http://localhost:3000
npm run build
```

## Deploy (Vercel)

New project from this repository with **Root Directory** `site` and the Next.js preset. Leave "Include files outside the root directory" on, since the build copies art from `../src/art`. Then add both domains, outrein.com and outrein.ai, in the project's Domains (make one redirect to the other).

Environment variables (all optional):

| Name | Default |
|---|---|
| `NEXT_PUBLIC_SITE_URL` | `https://outrein.com` |
| `NEXT_PUBLIC_DOWNLOAD_URL` | GitHub releases, latest |
| `NEXT_PUBLIC_SOURCE_URL` | the GitHub repository |
| `MONGODB_URI`, `MONGODB_DB`, `ADMIN_PASSWORD` | none. For the usage map: see [docs/usage-sharing.md](../docs/usage-sharing.md) |

## Brand mark

The header, footer, and browser tab use the app icon. Rebuild the rasters after the app icon changes:

```sh
python3 scripts/generate-site-icons.py
```

The script reads `../src-tauri/icons/1024x1024.png`, downscales with premultiplied Lanczos, and lightly sharpens the small sizes. Nav art is served at 32, 64, and 96 px as WebP, with PNG fallbacks. The icon keeps its own rounded tile and transparent corners.

| File | What it is |
|---|---|
| `src/components/BrandIcon.tsx` | The nav and footer image, with 1x/2x/3x `srcset`. |
| `public/brand-icon-32.webp`, `public/brand-icon-64.webp`, `public/brand-icon-96.webp` | Nav and footer icon at 1x, 2x, and 3x. |
| `public/brand-icon-32.png`, `public/brand-icon-64.png`, `public/brand-icon-96.png` | PNG fallbacks of the same sizes. |
| `public/favicon-16.png`, `public/favicon-32.png`, `public/favicon-48.png`, `public/favicon.ico` | Tab icons. |
| `public/apple-touch-icon.png` | 180×180 app icon. |

`public/brand/` is still copied from `../brand/outrein` for lockups and the older tile files. Tab icons come from the files in the table above.

## Usage map

`/world` shows a few facts from Macs whose people chose to share, and `/admin` shows the details behind a password. Without a database, `/world` says that the first lamps are being lit and `/admin` is closed. Setup and rules are in [docs/usage-sharing.md](../docs/usage-sharing.md). `scripts/make-world.mjs` draws the map.

## Docs

The docs live at `/docs`, with a glossary at `/docs/glossary`.

- Pages are MDX in `src/content/docs/<slug>.mdx`. To add one, write the file, add it to a group in `src/lib/docs.ts`, and add it to the `CONTENT` list in `src/app/docs/[slug]/page.tsx`.
- Glossary terms are in `src/content/glossary.ts`. Link to one with `/docs/glossary#<id>` or `<Term id="...">`.
- MDX pages can use `Callout`, `Figure`, `Picture`, `Steps`, `Kbd`, `Cards`, `Card` and `Term` (see `src/components/docs/mdx.tsx`).
- Search reads `/docs/search.json`, built at build time from the MDX and the glossary.
- `scripts/docs/shots.cjs` takes the app screenshots in `public/shots` (light and dark) from the app's browser preview: run `npx vite --port 5199` in the repo root first. Lab screens pass `lab=1` so Model Lab shows inside Library; every other shot uses the default sidebar, with Library folded.
- The home page is organised around three promises: private, free, and gets smarter. Feature sections use short clips in `public/demo/clips` that play only when in view.
