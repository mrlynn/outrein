import { describe, expect, it } from "vitest";
import type { RoostAlert, RoostWork } from "../api";
import { alertNotices, birds, headline, hours, needs, projectDays, spanLabel, spans, summary } from "./roost";
import { ROOST_NOW as NOW, ROOST_OUTSIDE, ROOST_WORK } from "./roostFixture";

const HOUR = 3_600_000;
const base = ROOST_WORK.find((w) => w.id === "f1")!;
const make = (w: Partial<RoostWork>): RoostWork => ({ ...base, projectId: null, projectName: null, who: null, startedAt: null, endedAt: null, ...w });

describe("roost", () => {
  it("puts the longest wait first, and one nobody timed last", () => {
    expect(needs(ROOST_WORK).map((w) => w.id)).toEqual(["w2", "w1", "dreams"]);
    expect(headline(ROOST_WORK)).toBe("Three things need you");
    expect(summary(ROOST_WORK, NOW)).toBe(
      "Start with New database layout, in Seed catalog. It has waited 42 min. 2 jobs are going by themselves. One failed.",
    );
  });

  it("tells of one or two waits by name, and of more in one notification", () => {
    const a = (id: string, from: string, more: Partial<RoostAlert> = {}): RoostAlert => ({ id, from, title: `Work ${id}`, project: null, chatId: null, ...more });
    expect(alertNotices([a("1", "Codex", { project: "Site" }), a("2", "Wren", { chatId: "c" })])).toEqual([
      { title: "Codex needs you", body: "Work 1 · Site" },
      { title: "Wren needs you", body: "Work 2", chatId: "c" },
    ]);
    expect(alertNotices([a("1", "Codex"), a("2", "Wren"), a("3", "Codex")])).toEqual([{ title: "3 things need you", body: "Codex, Wren" }]);
  });

  it("says so plainly when nothing waits or nothing ran", () => {
    expect(headline([])).toBe("Nothing needs you");
    expect(summary([], NOW)).toMatch(/you'll see it here/);
    expect(summary([base], NOW)).toBe("One job ended today.");
  });

  it("always has Outrein on the branch, then those who need you", () => {
    expect(birds([]).map((b) => [b.name, b.status, b.lit])).toEqual([["Outrein", "Quiet today", false]]);
    const flock = birds(ROOST_WORK);
    expect(flock.map((b) => b.name)).toEqual(["Outrein", "Wren", "Rook", "Scout"]);
    expect(flock[0].status).toBe("2 waiting, 2 working");
    expect(flock[2].lit).toBe(false);
  });

  it("orders projects by the longest wait, then what is going, and keeps loose work last", () => {
    expect(projectDays(ROOST_WORK, NOW).map((d) => d.name)).toEqual(["Seed catalog", "Newsletter", "Site refresh", "Other work"]);
  });

  it("splits a wait from the work before it", () => {
    const [worked, waits] = spans(ROOST_WORK.find((w) => w.id === "w2")!, NOW - 6 * HOUR, NOW);
    expect([worked.tone, waits.tone]).toEqual(["finished", "waiting"]);
    expect(worked.to).toBe(waits.from);
    expect(waits.to).toBe(NOW);
    expect(spanLabel(worked)).toContain("New database layout, worked");
    expect(spanLabel(waits)).toContain("waiting for you, since");
  });

  it("doesn't let an old wait stretch the day", () => {
    const old = make({ stage: "waiting", startedAt: NOW - 72 * HOUR, since: NOW - 48 * HOUR });
    const { from, to } = hours([old], NOW);
    expect(to - from).toBeLessThanOrEqual(3 * HOUR);
    const drawn = spans(old, from, to);
    expect(drawn.map((s) => [s.tone, s.from])).toEqual([["waiting", from]]);
  });

  it("gives work at the same time a row of its own", () => {
    const a = make({ id: "a", startedAt: NOW - 3 * HOUR, endedAt: NOW - HOUR });
    const b = make({ id: "b", startedAt: NOW - 2 * HOUR, endedAt: NOW - HOUR / 2 });
    const c = make({ id: "c", startedAt: NOW - HOUR, endedAt: NOW });
    const [lane] = projectDays([a, b, c], NOW)[0].lanes;
    expect(lane.rows.map((r) => r.map((s) => s.work.id))).toEqual([["a", "c"], ["b"]]);
  });

  it("puts another tool in the project it works for, or under its folder's name", () => {
    const days = projectDays([...ROOST_WORK, ...ROOST_OUTSIDE], NOW);
    const garden = days.find((d) => d.id === "p1")!;
    expect(garden.lanes.map((l) => l.name)).toContain("Claude Code");
    const folder = days.find((d) => d.name === "weather-station")!;
    expect([folder.id, folder.line]).toEqual([null, "Claude Code is working on Tidy the parser."]);
    expect(birds(ROOST_OUTSIDE).map((b) => [b.name, b.status])).toEqual([["Outrein", "Quiet today"], ["Claude Code", "1 waiting, 1 working"], ["GitHub", "1 waiting, 1 working"], ["Codex", "1 waiting"]]);
  });

  it("puts pull requests after work that stands still, however long they wait", () => {
    const ids = needs([...ROOST_WORK, ...ROOST_OUTSIDE]).map((w) => w.id);
    expect(ids.slice(0, 2)).toEqual(["w2", "c1"]);
    expect(ids[ids.length - 1]).toBe("g1");
    expect(summary(ROOST_OUTSIDE.filter((w) => w.id === "g2"), NOW)).toBe("GitHub is checking Bigger photos, in Site refresh.");
  });

  it("says when it last heard, and never calls that finished", () => {
    const lost = make({ source: "claude-code", app: "Claude Code", stage: "unheard", startedAt: NOW - 2 * HOUR, endedAt: NOW - HOUR });
    expect(birds([lost])[1].status).toMatch(/^Last heard, /);
    expect(summary([lost], NOW)).not.toMatch(/ended/);
    expect(spanLabel(spans(lost, NOW - 3 * HOUR, NOW)[0])).toContain("not heard from since");
  });
});
