# outrein.com

The marketing site for Outrein, for outrein.com and outrein.ai. Next.js (App Router) and Material UI, in the app's engraved look.

## What's special

- **The hero is the app's living plate** (`src/art/land.ts`, `Panorama.tsx`), keeping **Philadelphia's** time of day, season and weather. Time and season come from the clock in `America/New_York`. Dawn, day, dusk and night follow sunrise and sunset. Weather is from [Open-Meteo](https://open-meteo.com) (no key, fetched from the browser and refreshed every 15 minutes). If that fails, the plate uses the app's seeded weather of the day. See `src/lib/philly.ts`. Visitors can try another time or weather under the plate.
- **One copy of the art.** `scripts/sync-art.mjs` copies the plate, the logo, Pip and the brand files from the app (`../src/art`, `../brand/outrein`) before every `dev`, `build` and `typecheck`. The copies are git-ignored, so edit the app's files. `plates.ts` is swapped for `scripts/plates.web.ts`, which has no Tauri.
- **The nav mark is the site's own.** The app's engraved Pip (`src/art/pipMark.ts`) is drawn for large sizes. At 20–28 px its feather cuts and hairline crest collapse into a blob, so the header and footer use a simplified Pip in `src/brand/pipMark.ts`, inlined by `src/components/BrandMark.tsx`. Fill is `currentColor`, coloured with `--oh-mark` (deep green `#005737` in light mode, ivory `#fff9ed` in dark mode). The link is named `Outrein home`; the SVG is `aria-hidden`. The large hero Pip is unchanged.
- **Screenshots** in `public/shots` are taken from the app's preview build, light and dark; the page shows the one that matches the visitor.
- **The demo movie** (`public/demo/outrein-demo.mp4`) is recorded from the preview build too, frame by frame, so it's smooth on any machine:

  ```sh
  # in the repo root
  npm ci && npx vite --port 5199 &
  node site/scripts/demo/record.cjs /tmp/demo light   # scenes are in scripts/demo/scenes.mjs
  bash site/scripts/demo/encode.sh /tmp/demo          # needs ffmpeg
  ```

  Keep `CHAPTERS` in `src/components/Demo.tsx` in step with `scenes.mjs` (6 seconds a scene).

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

## Brand mark

The small Pip used in the nav, the footer and the browser tab lives with the site. The synced app art keeps the large engraved drawing.

| File | What it is |
|---|---|
| `src/brand/pipMark.ts` | The path and `0 0 24 24` viewBox. Edit this when the mark changes. |
| `src/components/BrandMark.tsx` | Inline SVG used by `Nav` and `Footer`. |
| `public/brand-mark.svg` | The same mark as a standalone SVG (`currentColor`). |
| `public/favicon.svg` | Tab icon. Deep green in light mode, ivory in dark mode. |
| `public/favicon-16.png`, `public/favicon-32.png`, `public/favicon.ico` | PNG and ICO fallbacks of the mark. |
| `public/apple-touch-icon.png` | 180×180 ivory mark on the deep-green tile. |

`public/brand/` is still copied from `../brand/outrein` for lockups and the older tile files. Tab icons come from the files in the table above.

## Docs

The docs live at `/docs`, with a glossary at `/docs/glossary`.

- Pages are MDX in `src/content/docs/<slug>.mdx`. To add one, write the file, add it to a group in `src/lib/docs.ts`, and add it to the `CONTENT` list in `src/app/docs/[slug]/page.tsx`.
- Glossary terms are in `src/content/glossary.ts`. Link to one with `/docs/glossary#<id>` or `<Term id="...">`.
- MDX pages can use `Callout`, `Figure`, `Picture`, `Steps`, `Kbd`, `Cards`, `Card` and `Term` (see `src/components/docs/mdx.tsx`).
- Search reads `/docs/search.json`, built at build time from the MDX and the glossary.
- `scripts/docs/shots.cjs` takes the app screenshots in `public/shots` (light and dark) from the app's browser preview: run `npx vite --port 5199` in the repo root first.
