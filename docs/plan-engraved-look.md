# Plan: the engraved look

Michael's mockup ([mockup.png](engraved-look/mockup.png)) sets the direction: a serif voice, a pale sea-glass palette, an engraved line-art landscape, and a calm home screen that asks "Where should we pick up?". This plan turns that into design tokens, an illustration system and a set of screen changes, mapped onto the current app, and splits the build into PRs.

## 1. The idea in one line

Claude's warmth, OpenHarness's own material. Claude leans on cream paper, terracotta and a sans-serif UI with serif replies. OpenHarness goes cooler and more bookish: evergreen ink on sea-glass paper, serif all the way through, and engraved landscapes that read like plates from an old field guide. Open land for open weights. Day is the working app; night is Sleep and Dream mode, drawn in the same hand.

What stays from Claude's design: generous whitespace, one big greeting, the composer as the centre of gravity, quiet chrome, a single strong accent used sparingly.

What is ours: the engraving plates (procedural, so they are crisp, tiny and themeable), the day/night pairing tied to Sleep mode, the green ink accent, small-caps eyebrows ("PROJECTS", "DREAM JOURNAL"), and the Dream Journal teaser on the home screen.

## 2. Design tokens

All of these land in `src/styles/native.css` (CSS variables) and `src/theme.ts` (MUI theme). The app already routes about 1,175 style values through `var(--oh-*)`, so most screens recolour from the token change alone. About 100 hard-coded hex and rgba values in components get moved onto tokens in the same PR.

### Colour

Sampled from the mockup, then tuned for contrast (body text is at least 7:1, secondary text and the accent at least 4.5:1 on their backgrounds).

| Token | Light | Dark | Use |
|---|---|---|---|
| `--oh-content` | `#f4f9f9` | `#0f1817` | Main canvas |
| `--oh-sidebar` | `#e1ecec` | `#0b1312` | Sidebar (opaque, see §5) |
| `--oh-elevated` | `#ffffff` | `#172322` | Composer, cards, popovers |
| `--oh-label` (ink) | `#0f1d24` | `#e4efec` | Body text, headings |
| `--oh-label-2` | `#4b5e63` | `#9fb3af` | Secondary text |
| `--oh-label-3` | `#8a9a9e` | `#5f726f` | Placeholders, hints |
| `--oh-separator` | `#d5dfdf` | `rgba(200,235,225,0.12)` | Hairlines |
| `--oh-fill` | `rgba(4,80,64,0.05)` | `rgba(170,230,210,0.06)` | Hover |
| `--oh-accent` | `#047a62` | `#5cc4a6` | Send button, links, unread dots, eyebrows |
| `--oh-accent-soft` | `#c9e5de` | `rgba(92,196,166,0.16)` | Selected sidebar row |
| `--oh-on-accent` | `#ffffff` | `#06201a` | Icon/text on the accent |
| `--oh-engrave` | `#0b6650` | `#8fd1bd` | Illustration ink |
| `--oh-code` | `#eaf2f1` | `#142120` | Code blocks |

Status colours shift to sit with the palette: green `#1f9d55` / `#4cc38a`, amber `#c27c0e` / `#e0a33a`, red `#c4413a` / `#ef6b62`. The run-lane colours in Lab views keep their hues but are desaturated a step so they do not shout against the paper.

### Type

- **Face:** Source Serif 4, variable, with optical sizes (SIL Open Font License, so it ships inside the app). Bundled from `@fontsource-variable/source-serif-4`, so it works offline. Optical sizing matters here: it makes 12–13px text sturdier and the 44px greeting finer, which is what makes the mockup look engraved rather than "Georgia".
- **Code:** stays on SF Mono / Menlo.
- **Numbers:** `font-variant-numeric: tabular-nums` on token counts, timings and Lab tables, so columns line up in a serif.
- **Scale** (up from today's 13px Mac default; the mockup reads at about 15px):

| Role | Size / line | Weight | Where |
|---|---|---|---|
| Display | 44 / 1.1 | 500, opsz 60 | Home greeting |
| Title | 22 / 1.25 | 600 | Page titles (project, settings) |
| Heading | 17 / 1.3 | 600 | Card and section titles |
| Body | 15 / 1.5 | 400 | Messages, sidebar rows, composer |
| Small | 13 / 1.4 | 400 | Meta, buttons, menus |
| Eyebrow | 11.5 / 1.2 | 600, small caps, 0.12em tracking, accent colour | "PROJECTS", "RECENTS", "DREAM JOURNAL" |

### Space, shape, depth

- Spacing keeps the 4px base (`--oh-space-1..7`), but the shell breathes more: sidebar rows 36px tall (from 28), sidebar 288px wide, content column 760px max with 48px side gutters.
- Radius: 10px for rows and buttons, 16px for the composer and cards, round send button (40px).
- Depth is almost flat: a 1px separator plus a very soft shadow (`0 1px 2px rgba(15,40,35,0.05), 0 8px 24px rgba(15,40,35,0.05)`) on the composer and popovers. No heavy drop shadows.
- Icons: MUI Outlined at 1.5px visual weight, ink colour, so they match the hairline engraving.

### Accent colour

Today the accent follows the macOS system accent. The engraved look depends on the evergreen ink, so the plan makes the brand green the default and adds Settings › General › "Use the macOS accent color" (off) for anyone who wants the old behaviour.

## 3. Illustrations

**Approach: procedural SVG engravings, drawn in code.** A small module (`src/art/engrave.ts`) draws each plate from a seed: hills hatched along their contours, sparse hatching on the sunlit slopes, a ray-burst sun, scalloped cloud hatches, stippled tree clumps. Everything is `stroke="currentColor"`, so the plate takes `--oh-engrave` and flips with light and dark for free.

Why this over a picture file: it stays sharp at any size, weighs a few kilobytes, recolours with the theme, can animate (rays draw in, a slow sunrise when a long run finishes), and it is ours rather than a copy of anyone's artwork. The PNG in the mockup is a reference for mood only; we do not ship it.

A first sketch from this approach (`sketch-dawn.png`, `sketch-night.png` in `docs/engraved-look/`) already reads as an engraved landscape. The build PR tunes line density, hill shapes and cloud forms toward the mockup.

The plates:

| Plate | Where | Notes |
|---|---|---|
| Dawn | Home screen (light) | The mockup's sunrise over rolling hills |
| Night | Home screen (dark), Sleep screen | Crescent moon, stippled stars, same hills |
| Dreaming | Dream Journal header, Go to Sleep dialog | Night plate with drifting cloud hatches |
| Small vignettes (one per empty state) | Empty project, empty Library, no models yet, Welcome | 120–160px tall spot plates: a lone tree, a path, a lantern |

Motion is gentle and respects "Reduce motion": the rays draw in over about 600ms on first load, nothing loops.

## 4. Screens that change

### Shell (every screen)

- **Sidebar** (`Sidebar.tsx`): logo + "OpenHarness" wordmark at the top; then New chat, Search, Model Lab (when Lab is on), Dream Journal with an accent dot when entries are unread; "PROJECTS" and "RECENTS" eyebrow groups; a footer with backend status ("Ollama connected" with a green dot, or "No model server" in amber, clicking opens Settings › Models) and the Settings gear. Go to Sleep moves into the Dream Journal row's menu and the command palette.
- **Toolbar** (`App.tsx` unified toolbar): left, a project picker breadcrumb (folder icon, project name, chevron); then a "New chat" button; right, the panel toggle for the artifacts/side panel. Model choice moves into the composer (below).
- The sidebar becomes an opaque tinted surface instead of macOS vibrancy (see §5).

### Home (new chat)

Replaces today's `EmptyState.tsx` model card with a new `HomeView`:

1. Dawn/night plate, centred, about 240px tall.
2. Greeting in Display type. "Where should we pick up?" by default; varies lightly by time of day and context ("Good evening. Where should we pick up?" only when it fits, never cute).
3. The composer, bigger and lifted: placeholder "Ask about {project}…" when a project is active, otherwise "Ask anything…"; inside its bottom row the attach (+) button, the model pill ("Qwen3 8B ⌄"), a Tools menu (the existing tools/mode options), and the round accent send button. Chat · Plan · Goal stays reachable from the Tools menu and its shortcuts.
4. Quick actions under the composer as quiet text buttons with icons: **Compare models** (opens Compare with the current prompt), **Review changes** (opens the newest pending changeset or thread review; hidden when there is none), plus up to two context ones (for example "Continue: Debug the streaming bug").
5. A hairline, then the **Dream Journal teaser**: moon icon, "DREAM JOURNAL" eyebrow, the newest unread finding as one serif line, and an arrow that opens the journal. Hidden when there is nothing new.

### Chat

- Messages in 15px serif with 1.5 line height in the 760px column. Your own messages sit in a soft `--oh-elevated` block; replies are plain text on the paper, no bubble.
- Code blocks on `--oh-code` with 10px radius; Shiki themes swapped for a light and a dark theme tinted toward the palette.
- Tool-call trace steps keep their structure but use hairlines and small caps labels instead of filled chips.
- The composer is the same component as on Home, docked at the bottom.

### Projects, Library, Dream Journal, Sleep

- Project page: Display-size project name, eyebrow section labels, cards on `--oh-elevated` with the soft shadow, a small vignette when empty.
- Dream Journal: Dreaming plate as the header; entries as serif paragraphs with dates in small caps.
- Sleep screen: the night plate full-width, slow star twinkle (off under Reduce motion).

### Everything else

Settings, dialogs, menus, Quick Ask, Compare, Lab and the command palette pick up the tokens and type automatically. One pass checks each for crowding at the larger type size and for any hard-coded colours left behind.

### Logo

The mockup shows a folded-ribbon "H" mark. The earlier logo concepts (`openharness/logo-concepts/`) never got a pick. Phase 2 uses the mockup's H drawn as a clean SVG in the accent green; the app icon follows in the last phase once you're happy with it.

## 5. Decisions (defaults the build will use unless you say otherwise)

1. **Serif everywhere**, including sidebar, menus and settings, as in the mockup. Fallback if it feels heavy in dense places: SF Pro for menus and settings forms only.
2. **Brand green accent by default**, with a setting to follow the macOS accent.
3. **Opaque tinted sidebar** instead of vibrancy, so the sea-glass colour is exact and does not pick up the desktop wallpaper. Vibrancy (and its `macOSPrivateApi` requirement) can stay for the Quick Ask panel.
4. **Procedural SVG plates**, not bitmap art.

## 6. Build phases

Each phase is one PR with light and dark screenshots from the existing Playwright preview harness. Merging a PR is the go-ahead for the next.

| PR | Scope | Visible result |
|---|---|---|
| 1. Tokens and type | New palette (light/dark), Source Serif 4 bundled, type scale, radius/shadow, MUI theme overrides, accent setting, hard-coded colours moved to tokens | The whole app turns sea-glass and serif in one step |
| 2. Shell | Sidebar restructure (wordmark, eyebrow groups, Dream Journal dot, backend status footer), toolbar project picker, opaque sidebar | The frame matches the mockup |
| 3. Home and plates | `src/art/engrave.ts` with Dawn/Night plates, `HomeView` (greeting, composer with model pill + Tools + round send, quick actions, Dream Journal teaser) | The mockup screen, working |
| 4. Chat | Message typography, code themes, trace styling, shared composer | Conversations read like the home screen |
| 5. The rest | Project page, Library, Dream Journal, Sleep, Welcome, empty-state vignettes, crowding pass over settings/dialogs/Lab, logo and app icon | Everything consistent |

No database migrations are needed for any phase. Tests that check visible text (sidebar labels, empty state) are updated alongside each PR.
