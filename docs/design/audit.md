# Design audit

This pass looked at every main screen in light and dark, using preview mode (`?preview=1&scheme=light|dark#…`) at 1440×900. Behavior stayed the same. The work is layout, type, grouping, and shared chrome.

The recipe branch `cursor/poetry-recipe-loop-0410` is already merged into `main` (pull request 34). Recipe run workspace files did not need a conflict-avoidance freeze.

## What felt inconsistent

**Two page shells.** Document screens used either `Page` in `learn.tsx` or `ScreenFrame` in `frame.tsx`. Titles, gutters, and max widths drifted. Both now read the shared type and layout tokens.

**Sidebar.** New chat, Model hub, Recipes, Search, Lab, and Dream Journal sat in one cramped stack. Shortcut hints (`⌘N`, `⌘1`) stayed visible and competed with labels. Groups are now Start, Library, Lab, and Night. Hints appear on hover or keyboard focus.

**Home and Chat.** Home was already the strongest screen. Chat keeps a readable column and the same composer. The grouped sidebar makes Chat feel like the place everything starts from. The model picker is the composer control (`Model: … Choose model`). Preview stubs that click, so the open menu is not in the screenshot set; Settings › Models covers servers and budgets.

**Model hub.** The Discover list and the model page used a custom split. Family nodes clipped long names (`Qwen2.5-7B-Instru…`). Discover names now wrap to two lines. Family nodes are wider and taller, and names wrap. The hub list uses the shared `SplitPane` at 400px.

**Compare, Test, Lab, Bake-off, Recall, leaderboard, Cost, Cards, Packs.** These share the Test tab bar and `ScreenFrame`. Empty Cards, Test, and leaderboard states were a single grey sentence. They now use `EmptyState`. Leaderboard “Last run” dates wrapped onto two lines; they stay on one line. Cost still appears as a chip on a run, with the same estimate wording.

**Runs.** The list and debugger used a viewport media query at 1180px. After the sidebar, that stacked the list above the debugger on a 1440px window. The shared split measures the content pane and stays side by side at this size. Filter chips use the 10px radius instead of mixed pills.

**Lessons.** The list was already calm. It keeps the document column and readable line length.

**Recipes.** Gallery filters were filled-accent pills, unlike other tab bars. Section labels were one-off uppercase type. Errors used `--oh-danger` with a hex fallback, and that variable was missing. Filters now use `TabBar`. Section labels use `SectionHeader`. Errors use `ErrorNote`. Overview and run workspace keep their existing layout; the poetry loop branch is already on main.

**Goal mode.** Progress notes used a single-line ellipsis, so the useful part of a turn disappeared. Notes wrap to two lines.

**Sleep and Dream Journal.** Sleep is a full-window night scene and stays that way. The journal keeps its night list and observatory. Contrast in dark mode holds.

**Settings.** Nine tabs were squeezed into 84px columns with 12px labels and 24px icons. Tabs wrap, labels are 13px, icons are 20px, and the hit target is a 10px rounded rect.

**Command palette and Search.** The selected row was a solid accent bar with white text. Both dialogs now use the soft accent highlight, matching sidebar selection. The palette list is taller so fewer commands hide in a short scroller. Palette corners match cards at 16px.

**Empty and error states.** Several screens invented their own empty copy block. Shared `EmptyState` and `ErrorState` cover Cards, Test, Recipes runs, the leaderboard, and recipe errors. `EmptyNote` / `ErrorNote` wrap those primitives.

**Tokens.** `--oh-danger` was referenced and never defined. It now aliases `--oh-red`. Card radius in CSS was 18px while the new card primitive used 16px; `--oh-radius-lg` is 16px everywhere.

## What stayed on purpose

Sleep remains a full-bleed night illustration. Home keeps the Chronicle plate. Recipe run workspace keeps its own split, because that layout is part of the recipe flow. Compare preview still opens on the fingerprint fixture. Recall preview still opens the map without the Test tab strip; that is preview wiring, not a layout change.

## Screenshots

Light and dark shots of the main screens are in `docs/screenshots/design/`. A few before shots sit next to them with a `before-` prefix.
