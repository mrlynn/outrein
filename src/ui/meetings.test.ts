import { describe, expect, it } from "vitest";
import type { MeetingRow } from "../api";
import { byDay, dayLabel, hits, howLong, matches, NO_FILTERS, whoWasThere } from "./meetings";

const row = (over: Partial<MeetingRow>): MeetingRow => ({
  conversationId: "a",
  title: "Zoom call",
  app: "Zoom",
  live: false,
  startedAt: new Date(2026, 11, 28, 9, 0).toISOString(),
  seconds: 600,
  projectId: null,
  people: [],
  unnamed: 0,
  ...over,
});
const now = new Date(2026, 11, 28, 12, 0);
const at = (month: number, day: number, hour = 9) => new Date(2026, month - 1, day, hour).toISOString();

describe("meetings", () => {
  it("groups by calendar day, not by 24 hours", () => {
    expect(dayLabel(at(12, 28, 0), now)).toBe("Today");
    // Thirteen hours ago, but the day before.
    expect(dayLabel(at(12, 27, 23), now)).toBe("Yesterday");
    expect(dayLabel(at(12, 22), now)).toBe("Last 7 days");
    expect(dayLabel(at(12, 21), now)).toBe("December 2026");
    const groups = byDay([row({}), row({ startedAt: at(12, 23) }), row({ startedAt: at(12, 22) }), row({ startedAt: at(11, 2) })], now);
    expect(groups.map((g) => [g.label, g.rows.length])).toEqual([["Today", 1], ["Last 7 days", 2], ["November 2026", 1]]);
  });

  it("says who was there without guessing", () => {
    expect(whoWasThere(row({}))).toBeNull();
    expect(whoWasThere(row({ unnamed: 1 }))).toBe("You and 1 other person");
    expect(whoWasThere(row({ people: ["Dana", "Theo"], unnamed: 2 }))).toBe("You, Dana, Theo and 2 other people");
    expect(howLong(5640)).toBe("1 h 34 min");
  });

  it("filters by person, project and time together", () => {
    const r = row({ people: ["Dana"], projectId: "p", startedAt: at(12, 1) });
    expect(matches(r, NO_FILTERS, now)).toBe(true);
    expect(matches(r, { person: "Dana", project: "p", when: "month" }, now)).toBe(true);
    expect(matches(r, { person: "Dana", project: "p", when: "week" }, now)).toBe(false);
    expect(matches(r, { person: "Theo", project: null, when: "any" }, now)).toBe(false);
  });

  it("finds a call by its title, by who was there and by what was said, once each", () => {
    const rows = [row({ conversationId: "a", title: "Launch", people: ["Dana"] }), row({ conversationId: "b" }), row({ conversationId: "c" })];
    const said = [
      { conversationId: "c", lines: [], more: 0 },
      { conversationId: "a", lines: [], more: 2 },
      { conversationId: "gone", lines: [], more: 0 },
    ];
    expect(hits(rows, said, "launch dana").map((h) => [h.row.conversationId, h.found?.more])).toEqual([["a", 2], ["c", 0]]);
    expect(hits(rows, [], "nobody")).toEqual([]);
  });
});
