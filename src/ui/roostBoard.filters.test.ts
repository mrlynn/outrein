import { describe, expect, it } from "vitest";
import { ROOST_BOARD, ROOST_NOW } from "./roostFixture";
import { cardState, chips, emptyReason, filtered, hasFilters, lastActivity, NO_FILTERS, recency, type Filters } from "./roostBoard";

const card = (id: string) => ROOST_BOARD.cards.find((c) => c.id === id)!;
const titles = (f: Filters) => filtered(ROOST_BOARD, ROOST_BOARD.cards, f, ROOST_NOW).map((c) => c.title);

describe("Roost's filters", () => {
  it("combines every dimension, each narrowing further", () => {
    // Project alone: both cards of Seed catalog.
    expect(titles({ ...NO_FILTERS, projects: ["Seed catalog"] })).toEqual(["Sowing calendar", "Print labels for seed packets", "New database layout", "Faster search", "Search ignores accents"]);
    // Project and stage together.
    expect(titles({ ...NO_FILTERS, projects: ["Seed catalog"], stages: ["working"] })).toEqual(["New database layout"]);
    // Kind alone.
    expect(titles({ ...NO_FILTERS, kinds: ["own"] })).toEqual(["Share a garden plan by link"]);
    expect(titles({ ...NO_FILTERS, kinds: ["pullRequest"] })).toEqual(["Bigger photos", "Smaller fonts"]);
  });

  it("finds who builds, tests or reviews a card, but not the board's unclaimed default plan", () => {
    // "Sowing calendar" has no choice or session of its own: the default build crew doesn't count it.
    expect(titles({ ...NO_FILTERS, hands: ["claude-code"] })).not.toContain("Sowing calendar");
    // Codex is named on the newest commit of "Bigger photos", and chosen to build "Print labels" alone.
    expect(titles({ ...NO_FILTERS, hands: ["codex"] })).toEqual(expect.arrayContaining(["Bigger photos", "Print labels for seed packets"]));
    // Naming a job narrows further: "Print labels" is Claude Code's to test, chosen for that card alone.
    expect(titles({ ...NO_FILTERS, hands: ["codex"], jobs: ["test"] })).not.toContain("Print labels for seed packets");
    expect(titles({ ...NO_FILTERS, hands: ["claude-code"], jobs: ["test"] })).toContain("Print labels for seed packets");
  });

  it("knows whether a card needs the person, is being worked on, or neither", () => {
    expect(cardState(card("you/weather#5"))).toBe("active");
    expect(cardState(card("you/seeds#32"))).toBe("idle");
    expect(titles({ ...NO_FILTERS, states: ["active"] })).toContain("Tidy the parser");
    expect(titles({ ...NO_FILTERS, states: ["idle"] })).not.toContain("Tidy the parser");
  });

  it("reads the most recent activity on a card, and how long ago that was", () => {
    expect(lastActivity(card("you/seeds#32"))).toBeNull();
    expect(lastActivity(card("you/weather#5"))).not.toBeNull();
    expect(recency(card("you/seeds#32"), ROOST_NOW)).toBeNull();
    expect(recency(card("you/weather#5"), ROOST_NOW)).toBe("today");
    const branch = (at: number) => [{ repo: "you/seeds", base: "main", name: "x", at }];
    expect(recency({ ...card("you/seeds#32"), branches: branch(ROOST_NOW - 3 * 24 * 3_600_000) }, ROOST_NOW)).toBe("week");
    expect(recency({ ...card("you/seeds#32"), branches: branch(ROOST_NOW - 30 * 24 * 3_600_000) }, ROOST_NOW)).toBe("older");
  });

  it("makes a chip for every active filter, each clearing only itself", () => {
    const f: Filters = { ...NO_FILTERS, projects: ["Seed catalog"], stages: ["working"] };
    expect(hasFilters(f)).toBe(true);
    expect(hasFilters(NO_FILTERS)).toBe(false);
    const on = chips(ROOST_BOARD, f);
    expect(on.map((c) => c.label)).toEqual(["Seed catalog", "Working"]);
    expect(on[0].clear).toEqual({ ...NO_FILTERS, stages: ["working"] });
  });

  it("says which filters left nothing, so it isn't a mystery", () => {
    const f: Filters = { ...NO_FILTERS, projects: ["Seed catalog"], kinds: ["own"] };
    expect(titles(f)).toEqual([]);
    expect(emptyReason(ROOST_BOARD, f)).toBe("Nothing matches Seed catalog, Own card.");
    expect(emptyReason(ROOST_BOARD, NO_FILTERS)).toBe("No card has that title or number.");
  });
});
