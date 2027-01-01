import { describe, expect, it } from "vitest";
import { ROOST_BOARD } from "./roostFixture";
import { chosen, starter, startOptions, assignmentDetail } from "./roostBoard";
const card = ROOST_BOARD.cards.find((c) => c.id === "roost-3")!;
describe("Roost assignment selection", () => {
  it("does not silently replace an unsupported selected agent", () => {
    const board = { ...ROOST_BOARD, choices: [{ card: card.id, job: "build" as const, who: ["outrein:local"] }] };
    expect(starter(board, card, "build")).toBeNull();
    expect(chosen(board, card.id, "build").hands.map((h) => h.key)).toEqual(["outrein:local"]);
  });
  it("requires explicit selection for multiple candidates", () => {
    expect(starter(ROOST_BOARD, card, "build")).toBeNull();
  });
  it("preserves an explicit empty task override", () => {
    const board = { ...ROOST_BOARD, choices: [...ROOST_BOARD.choices, { card: card.id, job: "build" as const, who: [] }] };
    expect(chosen(board, card.id, "build")).toEqual({ hands: [], own: true });
  });
});

it("rejects disabled, unknown-version and unavailable capabilities without dropping work", () => {
  for (const patch of [{ enabled: false }, { version: 99 }, { availability: "unknown" }]) {
    const board = { ...ROOST_BOARD, choices: [{ card: card.id, job: "build" as const, who: ["claude-code"] }], capabilities: ROOST_BOARD.capabilities.map((c) => ({ ...c, ...patch })) } as typeof ROOST_BOARD;
    expect(startOptions(board, card, "build")).toEqual([]);
    expect(board.cards).toBe(ROOST_BOARD.cards);
  }
});
it("shows a native profile's selected model with an explicit copy path", () => {
  const board = { ...ROOST_BOARD, choices: [{ card: card.id, job: "build" as const, who: ["outrein:local"] }], capabilities: [{ ...ROOST_BOARD.capabilities[0], agentId: "outrein:local", adapterId: "outrein", model: "ollama::local-model", startJobs: [] }] };
  expect(assignmentDetail(board, card, "build")).toContain("ollama::local-model");
  expect(assignmentDetail(board, card, "build")).toContain("copy the task");
  expect(startOptions(board, card, "build")).toEqual([]);
});
