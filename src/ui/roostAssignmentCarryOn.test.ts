import { describe, expect, it } from "vitest";
import type { RoostCard } from "../api";
import { ROOST_BOARD } from "./roostFixture";
import { canStart, starter, startOptions } from "./roostBoard";

const own = ROOST_BOARD.cards.find((c) => c.id === "roost-3")!;
const branch = { repo: "fixture/repo", base: "main", name: "outrein/roost-3", at: 1 };
const card: RoostCard = {
  ...own,
  column: "working",
  branches: [branch],
  started: { tool: "claude-code", job: "build", session: "fixture", folder: "/fixture", branch: branch.name, running: false },
};
const board = { ...ROOST_BOARD, choices: [{ card: card.id, job: "build" as const, who: ["claude-code"] }] };

describe("WP05 with main's pushed-branch carry-on path", () => {
  it("allows the assigned capable agent to carry on only its own pushed branch", () => {
    expect(canStart(board, card)).toBe(true);
    expect(starter(board, card, "build")).toBe("claude-code");
    expect(canStart(board, { ...card, branches: [{ ...branch, name: "someone-else/branch" }] })).toBe(false);
    expect(canStart(board, { ...card, mine: false })).toBe(false);
  });
  it("does not let carry-on bypass source consent, capability validation or explicit selection", () => {
    for (const capability of [{ enabled: false }, { version: 99 }, { availability: "unknown" }]) {
      const unavailable = { ...board, capabilities: board.capabilities.map((c) => ({ ...c, ...capability })) } as typeof board;
      expect(canStart(unavailable, card)).toBe(false);
      expect(startOptions(unavailable, card, "build")).toEqual([]);
    }
    const observeOnly = { ...board, choices: [{ card: card.id, job: "build" as const, who: ["grok-bot"] }] };
    expect(canStart(observeOnly, card)).toBe(false);
    expect(starter(observeOnly, card, "build")).toBeNull();
    expect(canStart(ROOST_BOARD, card)).toBe(true);
    expect(starter(ROOST_BOARD, card, "build")).toBeNull();
  });
});
