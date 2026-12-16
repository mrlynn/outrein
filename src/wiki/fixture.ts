import type { WikiInfo } from "../api";

/** A Breakout project's wiki after a couple of chats, for the preview and tests. */
export const WIKI: WikiInfo = {
  enabled: true,
  dir: "/Users/you/Library/Application Support/com.outrein.app/wikis/pp1",
  pages: [
    { path: "pages/overview.md", title: "Overview", summary: "What the game is, how to run it, where things live", category: "Pages" },
    { path: "pages/components/game-loop.md", title: "Game loop", summary: "requestAnimationFrame loop, update then draw, fixed 60 Hz step", category: "Components" },
    { path: "pages/components/levels.md", title: "Levels", summary: "LEVELS array of brick layouts; level index is 0-based", category: "Components" },
    { path: "pages/decisions/scoring.md", title: "Scoring", summary: "10 points a brick, ×2 on the last level; why there are no combos", category: "Decisions" },
    { path: "pages/sources/design-notes.md", title: "Design notes (source)", summary: "Summary of the original design notes", category: "Sources" },
  ],
  sources: ["sources/design-notes.md"],
  log: [
    "[2026-12-14] update | pages/components/levels.md — LEVELS index is 0-based",
    "[2026-12-14] create | pages/decisions/scoring.md — 10 points a brick, ×2 on the last level",
    "[2026-12-14] create | pages/components/game-loop.md — requestAnimationFrame loop",
    "[2026-12-14] source | sources/design-notes.md (from Design Notes.pdf)",
    "[2026-12-14] start | wiki started",
  ],
  schema: "# How this wiki works\n\nThis wiki is the project's long-term memory.",
};

export const WIKI_PAGE =
  "# Levels\n\nLevels live in `src/levels.ts` as the `LEVELS` array. Each level is a grid of brick rows.\n\n- The current level index is **0-based**; `level === LEVELS.length` means the player won. (Checked in `src/game.ts`, 2026-12-14.)\n- Brick colours come from the row, not the level.\n\nSee also [Game loop](game-loop.md) and [Scoring](../decisions/scoring.md).";

/** The Garden project's wiki, for the preview's project page. */
export const GARDEN_WIKI: WikiInfo = {
  enabled: true,
  dir: "/Users/you/Library/Application Support/com.outrein.app/wikis/pp1",
  pages: [
    { path: "pages/overview.md", title: "Overview", summary: "Three raised beds and a greenhouse, June to October", category: "Pages" },
    { path: "pages/beds/bed-plan.md", title: "Bed plan", summary: "What grows where in 2026, with spacing in centimetres", category: "Beds" },
    { path: "pages/beds/soil.md", title: "Soil and compost", summary: "60 % topsoil, 30 % compost, 10 % grit; top up 5 cm each spring", category: "Beds" },
    { path: "pages/decisions/drip-irrigation.md", title: "Drip irrigation", summary: "Why drip lines over soaker hoses; one timer per bed", category: "Decisions" },
    { path: "pages/decisions/no-dig.md", title: "No-dig beds", summary: "Mulch, don't turn; why we stopped double digging", category: "Decisions" },
    { path: "pages/sources/seed-catalogue.md", title: "Seed catalogue (source)", summary: "Varieties, days to maturity and sowing windows", category: "Sources" },
  ],
  sources: ["sources/seed-catalogue.md"],
  log: [
    "[2026-12-15] update | pages/beds/bed-plan.md — basil moved next to the tomatoes",
    "[2026-12-15] create | pages/decisions/drip-irrigation.md — one timer per bed",
    "[2026-12-14] create | pages/beds/soil.md — compost ratios for raised beds",
    "[2026-12-14] source | sources/seed-catalogue.md (from Seed catalogue.pdf)",
    "[2026-12-14] start | wiki started",
  ],
  schema: "# How this wiki works\n\nThis wiki is the project's long-term memory. Chats read `index.md` first, then the pages they need.",
};

export const GARDEN_WIKI_PAGES: Record<string, string> = {
  "index.md":
    "# Index\n\n## Pages\n- [Overview](pages/overview.md): Three raised beds and a greenhouse, June to October\n\n## Beds\n- [Bed plan](pages/beds/bed-plan.md): What grows where in 2026\n- [Soil and compost](pages/beds/soil.md): 60 % topsoil, 30 % compost, 10 % grit\n\n## Decisions\n- [Drip irrigation](pages/decisions/drip-irrigation.md): one timer per bed\n- [No-dig beds](pages/decisions/no-dig.md): mulch, don't turn\n\n## Sources\n- [Seed catalogue](pages/sources/seed-catalogue.md)",
  "pages/overview.md":
    "# Garden overview\n\nThree raised beds (1.2 m × 2.4 m each) and a small greenhouse, harvesting from June to October. Zone 7a: the last frost is around **April 15**, the first around October 20.\n\n## Where things live\n\n| What | Where |\n| --- | --- |\n| Bed plan | `beds-2026.md` in the project folder |\n| Sowing calendar | `sowing-calendar.md` |\n| Seed list | `Seed catalogue.pdf` (library) |\n\n## How the season runs\n\n1. Sow tomatoes, peppers and basil indoors from late February.\n2. Harden them off in the greenhouse through April.\n3. Plant out after the last frost; direct-sow beans and squash in May.\n\nSee the [bed plan](beds/bed-plan.md) for spacing and [no-dig beds](decisions/no-dig.md) for how the soil is kept.\n\n> Keep plans to what one person can do on weekends.",
  "pages/beds/bed-plan.md":
    "# Bed plan\n\n- **Bed 1:** tomatoes at 60 cm, basil between them at 25 cm.\n- **Bed 2:** climbing beans on the north edge, squash at 90 cm.\n- **Bed 3:** carrots, beets and radish in rows 20 cm apart.\n\nThe greenhouse holds peppers and the tomato starts until May. Compost goes in each spring; see [Soil and compost](soil.md).",
  "pages/beds/soil.md": "# Soil and compost\n\nFill with 60 % topsoil, 30 % compost and 10 % grit. Top up with 5 cm of compost every spring.",
  "pages/decisions/drip-irrigation.md": "# Drip irrigation\n\nDrip lines over soaker hoses: they water evenly on a slope and last longer. One timer per bed, so bed 3 can run dry while the tomatoes get more.",
  "pages/decisions/no-dig.md": "# No-dig beds\n\nMulch with compost instead of turning the soil. It keeps the structure and the worms, and saves a weekend every spring.",
  "pages/sources/seed-catalogue.md": "# Seed catalogue (source)\n\nSummary of `Seed catalogue.pdf`: varieties, days to maturity and sowing windows.",
};
