# Design system

Outrein uses one visual language across Chat, the Model hub, Lab, Recipes, Night, Settings, and dialogs. Tokens live in `src/design/tokens.ts` and `src/styles/native.css`. Shared layout pieces live in `src/components/design.tsx`. The MUI theme in `src/theme.ts` reads the same scale.

CSS variables stay the runtime source of truth, because they flip with light and dark. TypeScript names the same numbers so layout code does not invent a second scale.

## Spacing

A 4px grid:

| Token | Size |
| --- | --- |
| `space[1]` / `--oh-space-1` | 4px |
| `space[2]` | 8px |
| `space[3]` | 12px |
| `space[4]` | 16px |
| `space[5]` | 24px |
| `space[6]` | 32px |
| `space[7]` | 48px |

Page gutters use 24px on a narrow window and 40px from the `sm` breakpoint up.

## Type

Titles (`h1`, the project name, a model's name, a logbook entry) are set in Source Serif 4 through `--oh-font-display`: any `h1` Typography gets it, and the `oh-display` class gives it to anything else. Everything you press or read at length stays in the system font. The font ships in the app; its license is `public/licenses/source-serif-4-OFL.txt`.

Section labels are 13px, semibold, sentence case and `--oh-label-2`. Do not track them out or set them in capitals.

The engraved scale from `docs/plan-engraved-look.md`:

| Token | Size | Use |
| --- | --- | --- |
| caption | 12px | Eyebrows, meta |
| small | 13px | Secondary lines, chips |
| body | 15px | Default UI text |
| callout / title3 | 17px | Subtitles |
| title2 | 22px | Dialog titles nearby |
| title1 | 28px | Compact titles |
| large | 34px | Page titles |
| display | 44px | Home greeting |

Body line height is 1.5. Reading columns stay near 680px so a paragraph does not run the full window.

## Radii, icons, elevation

| Token | Value |
| --- | --- |
| radius xs / sm / md / lg / xl | 6 / 10 / 14 / 16 / 22 |
| icon sm / md / lg | 16 / 18 / 20 |
| card shadow | `--oh-shadow-card` |
| popover shadow | `--oh-shadow-pop` |

Buttons, chips, nav rows, and settings tabs use the 10px radius. Cards and dialogs use 16px. Pills that mark fit (`Fits`, `Tight`) stay fully rounded.

## Color

Light paper is sea-glass (`#f4f9f9` content, `#e1ecec` sidebar). Dark paper is deep green-black (`#0f1817` content, `#0b1312` sidebar). Labels, separators, fills, and the brand accent are CSS variables (`--oh-label`, `--oh-accent`, and the rest). Danger uses `--oh-red` (also aliased as `--oh-danger`).

Amber, the light in the cottage window on the home plate, has one meaning: something is running, new or waiting for you. Use `--oh-lamp` for text, `--oh-lamp-mark` for dots, ticks and badges, and `--oh-lamp-soft` for a faint glow. Green stays for actions, selection and passes.

Selected rows use `--oh-accent-soft` with the label color, so a highlight stays readable in both schemes. Solid accent fill is reserved for primary actions such as Save, Download, and Begin.

## Motion

Durations: 120 / 160 / 200 / 240ms, ease-out `cubic-bezier(0.2, 0.9, 0.3, 1)`. `prefers-reduced-motion: reduce` turns off plate drift, shimmer, and sheet animation in `native.css`.

## Layout

| Token | Width | Use |
| --- | --- | --- |
| sidebar | 272px | Left navigation |
| page | 1040px | Document screens |
| chat | 800px | Conversation column |
| reading | 680px | Long prose |
| settings | 860px | Settings sheet |
| list | 300px | Runs list default |
| hubList | 400px | Model hub list default |

Primitives:

- **Page / ScreenFrame.** Large title, optional subtitle and actions, shared max width.
- **ContentColumn.** A centered column with the page gutter.
- **SplitPane.** List and detail side by side, with a drag handle and arrow-key resize. Stacks when the pane itself is narrower than 900px. The Model hub list starts at 400px; Runs starts at 300px. Width is remembered in `localStorage`.
- **SidePanel.** A labeled aside with its own scroll.
- **Card.** Elevated paper, 16px corners, the shared card shadow.
- **SectionHeader.** Quiet sentence-case label with an optional trailing action.
- **EmptyState / ErrorState.** Pip, a title, a sentence. Errors use `role="alert"` and the red token.
- **LoadingState.** A reserved block with a short status line, so a list does not jump while it loads.
- **SearchField.** Shared search on Activity, Memory, and Shared recipes. ⌘F focuses it.
- **ListRow.** Hover, pressed, and keyboard focus for Activity and Memory rows. Arrow keys move between rows.
- **StatusPill.** Compact quiet, waiting, failed, or selected marks.
- **FilterChip / Toolbar.** Quiet chips on a wrapping toolbar.
- **TabBar.** Pill tabs used on Model hub, Test, Recipes, and Dream Journal.

`EmptyNote` and `ErrorNote` in `learn.tsx` now render the shared empty and error states, so older call sites pick up the same look.

## Controls

- Buttons: MUI small, 30px min height, 10px radius, no ripple.
- Icon buttons: 18px icons by default, 20px in the sidebar.
- Chips: 30px tall, 13px type, 10px radius.
- Focus: 3px `--oh-accent-ring` on buttons, fields, rows, and the split handle.
- Keyboard: list rows move with arrow keys; the split handle resizes with Left and Right.

## How to use it

Import tokens from `src/design/tokens.ts` and primitives from `src/components/design.tsx`. Prefer a token when a spacing, type, radius, or width value already exists. Keep one-off numbers only when the layout truly needs them (for example a graph node size).
