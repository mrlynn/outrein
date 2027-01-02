import { describe, expect, it } from "vitest";
import type { RoostCard } from "../api";
import { hands, inColumn, way } from "./roostBoard";
import { ROOST_BOARD, ROOST_BOARD_LIVE, ROOST_NOW } from "./roostFixture";
import { jobState, latest, livePill, looseFor, past, recent, trusted } from "./roostLive";

const card = (id: string, board = ROOST_BOARD_LIVE) => board.cards.find((c) => c.id === id)!;
const building = card("you/seeds#41");
const testing = card("you/site#88");
const heard = card("you/weather#5");
const idle = card("you/seeds#40");
const states = (c: RoostCard) => (["build", "test", "review"] as const).map((j) => jobState(c, j, ROOST_NOW).label);

describe("what is live on the board", () => {
  it("names the job of a session that Roost started, and doesn't guess for another", () => {
    expect([building, testing, heard, idle].map(livePill)).toEqual(["Building now", "Testing now", null, null]);
    const elsewhere = { ...building, started: null };
    expect(livePill(elsewhere)).toBe("Working now");
    expect(states(elsewhere)).toEqual(["Not known", "Not started", "Not started"]);
    // Another session on the same card isn't the one Roost started.
    expect(livePill({ ...building, started: { ...building.started!, session: "other" } })).toBe("Working now");
    expect(livePill({ ...building, started: { ...building.started!, session: "" } })).toBe("Working now");
  });

  it("says how far each of the three jobs is", () => {
    expect(states(building)).toEqual(["Working now", "Not started", "Not started"]);
    expect(states(testing)).toEqual(["Done", "Working now", "Not started"]);
    expect(states(idle)).toEqual(["Begun", "Not started", "Not started"]);
    expect(states(card("you/seeds#28"))).toEqual(["Done", "Done", "Found problems"]);
    const waiting = { ...testing, work: testing.work.map((w) => ({ ...w, stage: "waiting" as const })) };
    expect(states(waiting)[1]).toBe("Waiting for you");
    const fixing = { ...testing, started: { ...testing.started!, job: "fix" as const } };
    expect(states(fixing)).toEqual(["Working now", "Not started", "Not started"]);
    expect(states(card("you/seeds#32"))).toEqual(["Not started", "Not started", "Not started"]);
  });

  it("marks the job being done on the way across the board, and only one step as now", () => {
    const now = (c: RoostCard) => way(ROOST_BOARD_LIVE, c).filter((s) => s.at === "now").map((s) => s.text);
    expect(now(testing)).toEqual(["Claude Code is testing it"]);
    expect(now(building)).toEqual(["Claude Code is building"]);
    expect(now(heard)).toEqual(["Codex was heard lately"]);
  });

  it("puts live work right after what needs you", () => {
    expect(inColumn([idle, heard, building, card("you/seeds#31")], "working").map((c) => c.id)).toEqual(["you/seeds#31", "you/seeds#41", "you/seeds#40", "you/weather#5"]);
  });

  it("calls nothing live once the board isn't answered any more", () => {
    expect(trusted([building], ROOST_NOW, ROOST_NOW + 5_000)[0]).toBe(building);
    const [lost] = trusted([building], ROOST_NOW, ROOST_NOW + 60_000);
    expect(livePill(lost)).toBeNull();
    expect(latest(lost, ROOST_NOW + 60_000)).toEqual({ at: ROOST_NOW, text: "Claude Code was heard", live: false });
  });

  it("lists cards and branches that changed lately, what is live first", () => {
    const list = recent(ROOST_BOARD_LIVE.cards, ROOST_BOARD_LIVE.branches, hands, ROOST_NOW);
    expect(list.slice(0, 5).map((r) => [r.title, r.latest.text])).toEqual([
      ["Search by sowing month", "Claude Code is building"],
      ["Bigger photos", "Claude Code is testing"],
      ["Tidy the parser", "Codex was heard"],
      ["New database layout", "Claude Code asked you"],
      ["codex/try-a-faster-index", "Last commit"],
    ]);
    expect(list.at(-1)!.title).toBe("Draft that nobody is on");
    // Nothing is known to have happened on an idea.
    expect(list.some((r) => r.title === "Sowing calendar")).toBe(false);
    const old = ROOST_BOARD_LIVE.branches.map((b) => ({ ...b, at: ROOST_NOW - 8 * 24 * 3_600_000 }));
    expect(recent([], old, hands, ROOST_NOW)).toEqual([]);
    // Another computer's clock can be ahead.
    const ahead = ROOST_BOARD_LIVE.branches.map((b) => ({ ...b, at: ROOST_NOW + 3_600_000 }));
    expect(recent([building], ahead, hands, ROOST_NOW)[0].title).toBe("Search by sowing month");
  });

  it("lets the filters of the board choose among the branches too", () => {
    const names = (...f: [string[], string, string]) => looseFor(ROOST_BOARD_LIVE, ...f).map((b) => b.name);
    expect(names([], "", "")).toHaveLength(2);
    expect(names(["codex"], "", "")).toEqual(["codex/try-a-faster-index"]);
    expect(names([], "Site refresh", "")).toEqual(["darker-footer"]);
    expect(names([], "", "Faster index")).toEqual(["codex/try-a-faster-index"]);
    expect(looseFor(ROOST_BOARD, [], "", "")).toEqual([]);
  });

  it("tells time in days once hours say little", () => {
    expect(past(ROOST_NOW - 90_000, ROOST_NOW)).toBe("1 min ago");
    expect(past(ROOST_NOW - 76 * 3_600_000, ROOST_NOW)).toBe("3 days ago");
  });
});
