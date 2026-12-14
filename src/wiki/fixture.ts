import type { WikiInfo } from "../api";

/** A Breakout project's wiki after a couple of chats, for the preview and tests. */
export const WIKI: WikiInfo = {
  enabled: true,
  dir: "/Users/you/Library/Application Support/dev.openharness.app/wikis/pp1",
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
