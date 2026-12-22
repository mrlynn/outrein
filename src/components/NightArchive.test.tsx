import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { NIGHTS } from "../sleep/fixture";
import { bucketNights } from "../sleep/nightArchive";
import { SHOW_EMPTY_RUNS_KEY } from "../sleep/nightDays";
import { NightArchive } from "./NightArchive";

afterEach(() => {
  cleanup();
  localStorage.removeItem(SHOW_EMPTY_RUNS_KEY);
});

const night = (id: string, date: string, pending = 0, extra: Partial<(typeof NIGHTS)[0]> = {}) => ({
  ...NIGHTS[0],
  id,
  startedAt: date,
  pending,
  seen: true,
  chats: 4,
  messages: 40,
  items: 8,
  summary: "Read 4 chats.",
  ...extra,
});
const empty = (id: string, date: string) => night(id, date, 0, { summary: "Nothing new to read.", chats: 0, messages: 0, items: 0 });
const now = new Date(2026, 11, 17, 12);
const today = new Date(2026, 11, 22, 12);
const history = [night("old", "2024-02-10T12:00:00", 3), night("month", "2026-11-05T12:00:00"), night("last", "2026-12-10T12:00:00"), night("new", "2026-12-17T12:00:00")];

it("sorts and assigns every night exactly once to local calendar buckets", () => {
  const groups = bucketNights(history, now);
  expect(groups.map((g) => g.label)).toEqual(["This week", "Last week", "November", "2024"]);
  expect(groups.flatMap((g) => g.nights.map((n) => n.id))).toEqual(["new", "last", "month", "old"]);
  expect(groups[3].children[0].label).toBe("February");
});
it("handles weeks across years and local midnight without fixed-day arithmetic", () => {
  const groups = bucketNights([night("sunday", "2025-12-28T23:59:00"), night("monday", "2025-12-29T00:00:00"), night("older", "2025-12-20T12:00:00")], new Date(2026, 0, 1, 12));
  expect(groups.map((g) => [g.label, g.nights[0].id])).toEqual([["This week", "monday"], ["Last week", "sunday"], ["2025", "older"]]);
});
it("keeps malformed dates accessible", () => {
  expect(bucketNights([night("unknown", "bad date")], now)[0].label).toBe("Undated");
});
it("collapses older history, keeps review counts visible, and opens an externally selected night", async () => {
  const select = vi.fn();
  const { rerender } = render(<NightArchive nights={history} selected="new" onSelect={select} now={now} />);
  expect(screen.queryByRole("button", { name: /Feb 10/ })).toBeNull();
  const year = screen.getByRole("button", { name: "2024, 1 day, 3 to review" });
  expect(year.getAttribute("aria-expanded")).toBe("false");
  await userEvent.click(year);
  await userEvent.click(screen.getByRole("button", { name: "February, 1 day, 3 to review" }));
  await userEvent.click(screen.getByRole("button", { name: /Feb 10/ }));
  expect(select).toHaveBeenCalledWith("old");
  await userEvent.click(year);
  rerender(<NightArchive nights={history} selected="old" onSelect={select} now={now} />);
  expect(screen.getByRole("button", { name: /Feb 10/ }).getAttribute("aria-current")).toBe("page");
});
it("keeps a decade of collapsed history out of the rendered row list", () => {
  const nights = Array.from({ length: 3650 }, (_, i) => night(String(i), new Date(2010, 0, i + 1, 12).toISOString()));
  render(<NightArchive nights={nights} selected={null} onSelect={() => {}} now={now} />);
  expect(screen.getAllByRole("button").length).toBeLessThanOrEqual(12);
});

it("shows one row per day and hides empty runs until asked", async () => {
  const select = vi.fn();
  const nights = [
    night("busy", "2026-12-22T04:21:00", 4, { seen: false, chats: 12, summary: "Read 12 chats." }),
    empty("q1", "2026-12-22T03:13:00"),
    empty("q2", "2026-12-22T02:00:00"),
    night("yday", "2026-12-21T22:10:00", 0, { chats: 8, summary: "Read 8 chats." }),
    empty("q3", "2026-12-21T12:40:00"),
  ];
  render(<NightArchive nights={nights} selected="busy" onSelect={select} now={today} />);
  expect(screen.getByRole("button", { name: /Today, 1 run · 12 chats read, 4 to review/ })).toBeTruthy();
  expect(screen.getByRole("button", { name: /Yesterday, 1 run · 8 chats read/ })).toBeTruthy();
  expect(screen.queryByText(/3:13/)).toBeNull();
  expect(screen.getByRole("button", { name: "This week, 2 days, 4 to review" })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Show empty runs" }));
  expect(localStorage.getItem(SHOW_EMPTY_RUNS_KEY)).toBe("1");
  expect(screen.getByRole("button", { name: /3:13/ })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: /Today/ }));
  expect(screen.queryByRole("button", { name: /3:13/ })).toBeNull();
});

it("expands a day with several meaningful runs and opens the newest one", async () => {
  const select = vi.fn();
  const nights = [
    night("late", "2026-12-22T16:00:00", 0, { chats: 2, summary: "Read 2 chats." }),
    night("early", "2026-12-22T04:21:00", 1, { chats: 12, summary: "Read 12 chats." }),
  ];
  render(<NightArchive nights={nights} selected={null} onSelect={select} now={today} />);
  await userEvent.click(screen.getByRole("button", { name: /Today, 2 runs · 14 chats read, 1 to review/ }));
  expect(select).toHaveBeenCalledWith("late");
  expect(screen.getByRole("button", { name: /4:21/ })).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: /4:21/ }));
  expect(select).toHaveBeenCalledWith("early");
});

it("shows a failed run and moves with the arrow keys", async () => {
  const select = vi.fn();
  const nights = [
    night("ok", "2026-12-22T04:21:00", 0, { chats: 12, summary: "Read 12 chats." }),
    night("fail", "2026-12-21T16:05:00", 0, { status: "failed", error: "stopped", summary: "", chats: 3 }),
  ];
  render(<NightArchive nights={nights} selected="ok" onSelect={select} now={today} />);
  expect(screen.getByRole("button", { name: /Yesterday, 1 run · 3 chats read · didn't finish/ })).toBeTruthy();
  const todayBtn = screen.getByRole("button", { name: /Today/ });
  todayBtn.focus();
  await userEvent.keyboard("{ArrowDown}");
  expect(document.activeElement?.getAttribute("data-nav")).toBe("day:2026-12-21");
  await userEvent.keyboard("{ArrowLeft}");
  expect(screen.getByRole("button", { name: /This week/ }).getAttribute("aria-expanded")).toBe("false");
});
