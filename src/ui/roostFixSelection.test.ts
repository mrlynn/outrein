import { describe, expect, it } from "vitest";
import { ROOST_BOARD_BOTH } from "./roostFixture";
import { starter, startOptions } from "./roostBoard";
const card = ROOST_BOARD_BOTH.cards.find((c) => c.id === "roost-3")!;
const board = { ...ROOST_BOARD_BOTH, choices: [{ card: card.id, job: "build" as const, who: ["claude-code"] }] };
describe("Fix uses an explicit capable agent, with the builder only suggested", () => {
  it("does not preselect even a single assigned builder", () => {
    expect(starter(board, card, "fix")).toBeNull();
    expect(starter(board, card, "build")).toBe("claude-code");
  });
  it("offers supported agents outside the builder assignment only for Fix", () => {
    expect(startOptions(board, card, "fix")).toEqual(["claude-code", "codex"]);
    expect(startOptions(board, card, "build")).toEqual(["claude-code"]);
  });
  it("still excludes disabled, unavailable and observe-only agents", () => {
    const disabled = { ...board, capabilities: board.capabilities.map((c) => c.agentId === "codex" ? { ...c, enabled: false } : c) };
    expect(startOptions(disabled, card, "fix")).toEqual(["claude-code"]);
    const unavailable = { ...board, capabilities: board.capabilities.map((c) => ({ ...c, availability: "unknown" as const })) };
    expect(startOptions(unavailable, card, "fix")).toEqual([]);
  });
});
