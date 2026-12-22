import { describe, expect, it } from "vitest";
import type { NightSummary } from "../api";
import { NIGHTS } from "./fixture";
import {
  dayLabel,
  dayOpenId,
  daySubtitle,
  groupDays,
  isEmptyRun,
  localDayKey,
  visibleRuns,
  weekCountLabel,
} from "./nightDays";

const night = (partial: Partial<NightSummary> & Pick<NightSummary, "id" | "startedAt">): NightSummary => ({
  ...NIGHTS[0],
  pending: 0,
  seen: true,
  error: null,
  status: "done",
  summary: "Read 4 chats.",
  chats: 4,
  messages: 40,
  items: 8,
  ...partial,
});

const empty = (id: string, startedAt: string) =>
  night({ id, startedAt, summary: "Nothing new to read.", chats: 0, messages: 0, items: 0 });

describe("empty runs", () => {
  it("treats a finished run that read nothing as empty", () => {
    expect(isEmptyRun(empty("q", "2026-12-22T03:13:00Z"))).toBe(true);
  });

  it("keeps failed, live, pending, woken, and skipped runs visible", () => {
    expect(isEmptyRun(night({ id: "f", startedAt: "2026-12-22T03:00:00Z", status: "failed", summary: "", chats: 0, messages: 0, items: 0, error: "stopped" }))).toBe(false);
    expect(isEmptyRun(night({ id: "r", startedAt: "2026-12-22T03:00:00Z", status: "running", summary: "", chats: 0, messages: 0, items: 0 }))).toBe(false);
    expect(isEmptyRun(night({ id: "p", startedAt: "2026-12-22T03:00:00Z", pending: 2, summary: "Nothing new to read.", chats: 0, messages: 0, items: 0 }))).toBe(false);
    expect(isEmptyRun(night({ id: "w", startedAt: "2026-12-22T03:00:00Z", status: "woken", summary: "Woken during sort.", chats: 0, messages: 0, items: 0 }))).toBe(false);
    expect(isEmptyRun(night({ id: "s", startedAt: "2026-12-22T03:00:00Z", status: "skipped", summary: "", chats: 0, messages: 0, items: 0 }))).toBe(false);
  });

  it("falls back to the summary when stats were not stored", () => {
    expect(isEmptyRun(night({ id: "old", startedAt: "2026-12-22T03:00:00Z", summary: "Nothing new to read.", chats: undefined, messages: undefined, items: undefined }))).toBe(true);
    expect(isEmptyRun(night({ id: "old2", startedAt: "2026-12-22T03:00:00Z", summary: "Read 3 chats.", chats: undefined, messages: undefined, items: undefined }))).toBe(false);
  });
});

describe("day grouping", () => {
  const now = new Date(2026, 11, 22, 12);

  it("buckets by the local calendar day, including midnight", () => {
    expect(localDayKey("2026-12-22T00:00:00")).toBe("2026-12-22");
    expect(localDayKey("2026-12-21T23:59:00")).toBe("2026-12-21");
    const days = groupDays(
      [
        night({ id: "late", startedAt: "2026-12-21T23:59:00" }),
        night({ id: "midnight", startedAt: "2026-12-22T00:00:00" }),
        empty("quiet", "2026-12-22T03:13:00"),
      ],
      now,
    );
    expect(days.map((d) => [d.label, d.nights.map((n) => n.id)])).toEqual([
      ["Today", ["quiet", "midnight"]],
      ["Yesterday", ["late"]],
    ]);
  });

  it("summarizes a mixed day and a quiet day in words", () => {
    const mixed = [night({ id: "a", startedAt: "2026-12-22T04:21:00", chats: 12 }), empty("b", "2026-12-22T03:13:00"), empty("c", "2026-12-22T02:00:00")];
    expect(daySubtitle(mixed, false)).toBe("1 run · 12 chats read");
    expect(daySubtitle(mixed, true)).toBe("3 runs · 12 chats read");
    expect(daySubtitle([empty("q1", "2026-12-22T03:00:00"), empty("q2", "2026-12-22T02:00:00")], false)).toBe("Nothing new");
    expect(daySubtitle([night({ id: "live", startedAt: "2026-12-22T11:00:00", status: "running" })], false)).toBe("Still dreaming");
    expect(daySubtitle([night({ id: "fail", startedAt: "2026-12-20T16:05:00", status: "failed", error: "stopped", chats: 3 })], false)).toBe("1 run · 3 chats read · didn't finish");
  });

  it("opens the newest meaningful run, and hides empty runs unless asked", () => {
    const runs = [empty("quiet", "2026-12-22T05:00:00"), night({ id: "real", startedAt: "2026-12-22T04:21:00" }), empty("older", "2026-12-22T02:00:00")];
    expect(dayOpenId(runs)).toBe("real");
    expect(visibleRuns(runs, false).map((n) => n.id)).toEqual(["real"]);
    expect(visibleRuns(runs, true).map((n) => n.id)).toEqual(["quiet", "real", "older"]);
    expect(dayOpenId([empty("only", "2026-12-22T02:00:00")])).toBe("only");
  });

  it("names today and yesterday, and writes week counts in words", () => {
    expect(dayLabel("2026-12-22", now)).toBe("Today");
    expect(dayLabel("2026-12-21", now)).toBe("Yesterday");
    expect(dayLabel("2026-12-20", now)).toMatch(/Dec 20/);
    expect(weekCountLabel(1, 0)).toBe("1 day");
    expect(weekCountLabel(4, 32)).toBe("4 days, 32 to review");
  });
});
