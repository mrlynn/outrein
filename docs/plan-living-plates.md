# Living plates: the long plate

_Design proposal for a new etched-plate paradigm in Outrein. Phase 1 of 4._

## The idea in one line

Every plate in the app today is a single print. The proposal is that there is **one land**, much wider than any window, and each plate is a window onto it. The land is cut in depth bands that slide past each other, the view drifts slowly along it, and when the app has something to say (work is running, it's late, you're back after a week) the view **glides to the place in the land that says it**. The windmill is not a different picture from the harbour: it is a mile up the road.

The craft should be felt before it's noticed. Someone opening Outrein for the first time watches the plate being cut in, line by line, back to front, and then realises a minute later that the hills are moving, very slowly, at different speeds, and that there is smoke coming out of the chimneys.

## What is in the prototype

`src/art/land.ts` builds the land; `src/art/Panorama.tsx` shows it. Try every option in the plate lab: `npm run dev`, then open `/src/art/lab/index.html` (query options are listed at the top of `lab.tsx`).

| Band | Depth | Repeats every | What is on it |
|---|---|---|---|
| Sky | 0 (still) | 1 view | Sun or moon, rays, stars. Heavenly things don't parallax. |
| Clouds | 0.06 + wind | 2,600 | Hatched cumulus, drifting on their own wind as well as the view. |
| Far | 0.18 | 2,400 | A mountain range, drawn thinner and paler: distance greys a print. |
| Mid | 0.45 | 2,800 | Rolling hills and stippled clumps of trees. |
| Mist | 0.7 | 2,000 | Only in mist: long broken strokes lying in the valleys. |
| Near | 1 | 3,200 | The places: windmill, fields and haystacks, a village with a steeple, a lake with a boat, a lighthouse on a headland, a fence and an open gate. |
| Foreground | 1.6 | 1,800 | A grassy bank and arching tall grass, moving faster than the view. That's what sells the depth. |

Each band is periodic. Its ridge is a sum of sines with a whole number of waves per period, so the drift never shows a seam, and nearer bands knock out (fill with paper) everything under their ridge, the way a single plate hides its own far hills.

### The motion vocabulary

| Motion | What it does | Speed |
|---|---|---|
| **Burin cut** | The first time a plate is shown, each band is wiped in left to right behind a feathered edge, back to front: sky, clouds, mountains, hills, places, grass. It looks as if it's being engraved. | 2.4 s per band, 0.26 s apart |
| **Drift** | The view travels along the land. | 7 units/s: the whole land goes by in about 8 minutes. You notice it on the second look. |
| **Glide** | When the resting place changes, the view eases (cubic in-out) the shorter way round, then lets the drift fade back in over 4 s instead of lurching. | 1.8 to 7 s, by distance |
| **Parallax lean** | The bands lean a few units away from the pointer, more for nearer bands. Eased, never twitchy. | ±14 units × depth |
| **Life** | Windmill sails turn (34 s a turn). Chimney smoke curls up and thins. The boat bobs and the water laps. A small flock crosses about once every 80 s. Stars breathe out of step. Sun rays breathe. Lit windows flicker at dusk and night. The lighthouse beam sweeps (a 3D turn faked with scaleX). | 5 to 80 s loops; only the wings are quicker |
| **Time of day** | Dawn (sun on the horizon, long rays), day (a full sun, high, short rays), dusk (low sun on the left, first stars, lit windows), night (crescent moon with a halo, stars, lit windows, the lighthouse lit). Light comes from the sun's side, so the hatching flips with it. | Follows the clock: 5 to 9, 9 to 17, 17 to 20, then night |
| **Weather** | Rain: two layers of fine slanted strokes at different speeds. Snow: two layers of stipple. Mist: its own band in the valleys, and the mountains fade back. | |

### Rules the motion keeps

1. **Nothing moves faster than it has to.** Apart from wings and the burin cut, no loop is shorter than 5 s, and nothing travels faster than a few pixels a second.
2. **Motion lives at the edge of attention.** Nothing flashes, pulses in sync, or moves near the greeting text. Twinkles and flickers run out of step so the picture never beats.
3. **Everything is ink.** No colour, no gradients except the faintest wash of ink round the sun. It flips with light and dark through `--oh-engrave` and `--oh-content`, like the plates today.
4. **Physics, not tweens.** Nearer things move faster, distant things are paler, light comes from the sun's side, smoke drifts with the wind.
5. **Reduce motion means a print.** Under `prefers-reduced-motion` there is no loop at all, no cut-in, no birds or weather: a still plate of the place.

## Cost

All motion is `transform` and `opacity`, so the compositor does it. The script loop moves six elements and is capped at 30 frames a second (the motion is slow enough that this is smooth); it stops when the plate is scrolled away (IntersectionObserver) or the window is hidden (`visibilitychange`), which also pauses every CSS loop.

Measured in the prototype: a land takes 65 to 145 ms to build (cold) and is about 570 KB of path data in about 60 paths per copy. That's fine for a lab but too much for the home screen, so Phase 2 does two things:

- Build lands off the main thread (or in idle time) and keep them by time of day, so the home screen never waits.
- Rasterise each band once per size, theme and time of day into a bitmap, and move bitmaps instead of SVG. WebKit then never re-rasterises vector tiles while the view drifts.

Phase 2 also adds a Settings › Appearance choice, **Plates: Living / Still**, and follows macOS Low Power Mode (passed from Tauri) to Still.

### Phase 2, as built

- **Lands are built in a worker** (`land.worker.ts`, cached by time of day in `landCache.ts`) and the build starts at launch, so Home doesn't wait.
- **Still lines are printed into bitmaps** (`raster.ts`): each band's non-moving strokes go through an SVG image into a PNG once, and the band shows it as a repeating background. Drawing data in the page went from about 1.1 MB to about 18 KB. Ink or size changes past 12% print it again.
- **Small life runs on the plate's own 30 fps loop**, not CSS. WebKit and Chromium restyle an SVG with running CSS animations on every display frame (120 Hz on ProMotion), even when the value barely moves. In headless Chromium with software rendering, the plate's main-thread cost went from 112 to about 60 ms a second. It's 0 when still. A real Mac with GPU compositing should do better; we'll check in the Tauri window.
- **It rests when nobody is looking.** The loop stops when the plate is off screen, the window is hidden, or Outrein loses focus.
- **Clouds have solid bodies.** They hide the sun, moon, rays and stars behind them, the way real clouds would.
- **Settings › General › "Bring the plates to life"** (on by default). Off, Low Power Mode on, or Reduce motion on, and the plate is a still print of the place.
- The plate is cut in once per launch, not on every return to Home. While threads are working, the windmill turns three times faster.

### Phase 3, as built

- **Welcome** shows the tour. The land is cut in at the harbour, then the view travels every 7 seconds past the lighthouse, the gate, the windmill, the fields and the village, while one line under the plate says what each place stands for. Pip stands on the land. With Reduce motion or plates off, it rests at the harbour.
- **Sleep** shows the long plate at night, resting on the lit lighthouse and drifting at a quarter of the speed, with no cut-in. Its own ink and ground colours (`--oh-engrave` and `--oh-content` set on the plate) let the hills stand dark against Sleep's glowing sky. The sky canvas above it is unchanged.
- **Dream Journal**: each night rests on its own stretch of the night land, chosen from the night's id, with mist in the valleys and a near-still drift.
- The setting and Low Power Mode now live inside `Panorama`, so every plate obeys them.

### Phase 4, as built

- **More land.** The near hills are now 4,800 units round (from 3,600), with three new places between the old ones: an **orchard** (three rows of fruit trees stepping down the slope) between the fields and the village, a **river under a stone bridge** in a shallow valley between the village and the harbour, and a **pine wood** in three loose clumps past the gate. Each pine is knocked out whole before it's drawn, back to front, so nearer trees cover the ones behind cleanly. The bridge has stone courses, an arch and its broken reflection.
- **Seasons**, from the month (northern hemisphere). Winter: snow on the ground (the hatching thins to the shaded slopes), snowcaps lower on the far peaks, bare branching trees, unhatched roofs and stacks, broken furrows, fewer grass tufts, an iced river. Spring: blossom on the orchard and ticks of new growth in the fields. Summer: full crowns. Autumn: denser stubble, a little fruit on the shaded side of the crowns, one fallen now and then.
- **Weather of the day.** `weatherFor(date)` rolls once per date, weighted by season (winter: snow 22%, mist 12%; spring: rain 18%, mist 12%; summer: rain 8%, mist 5%; autumn: mist 20%, rain 15%), so it's the same all day and clear most days (about 3 days in 4). No location and no network: the real-weather opt-in from question 1 isn't built.
- Home passes the season and the day's weather. The Welcome tour gets a seventh stop, the bridge: "It bridges Ollama, LM Studio and MLX." The lab and the showcase artifact have a season control and the three new places.
- Lands are cached per time of day and season, and built in the worker as before.

![The seasons: winter bridge in snow, spring orchard, summer bridge, autumn orchard at dusk in mist](living-plates/phase4-seasons.png)

**Winter**: from the bridge, past the lighthouse and the gate, into the wood, in snow.

![Winter](living-plates/phase4-winter.gif)

## Where it lives

| Surface | Today | Proposed |
|---|---|---|
| Home | One plate per greeting (story plates) | The long plate. The greeting picks the resting place: working → windmill, garden project → fields, evening → village, weekend → harbour, late → lighthouse, back after a while → gate. Time of day follows the clock. |
| Welcome (first run) | Path vignette | **The tour.** The land is cut in, then the view travels the whole way round past every place while the welcome copy changes beside it. This is the "how did they make this" moment. |
| Sleep screen | Night plate, twinkle | The long plate at night, drifting at a quarter speed, lighthouse lit, no cut-in. |
| Dream Journal | Dreaming plates, drift | Each night's entry gets a still from a different stretch of the land at night, seeded by the date. |
| Empty states | Tree, path, lantern vignettes | Keep them, add one small life each: leaves stirring, the lantern's flame, a bird landing on the path. |

## Phases

1. **This PR: proposal and lab.** The engine, the lab page, recordings. Nothing in the app changes yet.
2. **Home.** The long plate on the home screen in place of the story plates, the greeting-to-place map, the clock, bitmaps for bands, the Living/Still setting, Low Power Mode. Tests for periodicity (each band's ends meet) and the reduce-motion path.
3. **Welcome tour, Sleep screen and Journal.**
4. **More land and seasons.** An orchard, a river and bridge, a wood. Seasons: snow on the ground in winter, blossom in spring, stubble fields after harvest. Weather of the day, seeded by the date (no network weather unless you want it).

## Questions for Michael

1. **Weather source.** The default is seeded by date, season and the Mac's time zone: no location and no network. Real weather would be an opt-in ("Match the plate to my local weather"), with macOS's own location prompt, the position rounded to about 10 km, one fetch an hour, and nothing kept off the Mac (WeatherKit, or Open-Meteo if Outrein stays non-commercial). No IP lookups. Telemetry stays a separate opt-in and never rides on this toggle. Do you want the opt-in in Phase 4?
2. **Pointer lean.** It's subtle (a few pixels), but it's the one motion that reacts to you. Keep it, or keep the plate entirely to itself?
3. **Drift speed.** About 8 minutes round the land. Slower and it reads as still; faster and it starts to pull the eye from the composer.

Merging this PR is the go-ahead for Phase 2.

## Recordings

Recorded from the plate lab with a stepped clock, so every frame is exact. Full-length MP4s are in the project files (`openharness/living-plates/`).

**First light**: the burin cut, then the drift and the pointer lean.

![First light](living-plates/a-first-light.gif)

**The journey**: windmill → village → harbour → gate, the way the home screen will move between greetings.

![Journey](living-plates/b-journey.gif)

**Night at the lighthouse** (dark): the beam sweeps, the boat bobs, the stars breathe.

![Night](living-plates/c-night.gif)

**Dusk rain**, **night snow** (dark) and **dawn mist**:

![Rain](living-plates/d-dusk-rain.gif)
![Snow](living-plates/e-snow.gif)
![Mist](living-plates/f-mist.gif)
