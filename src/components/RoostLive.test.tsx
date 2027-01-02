import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ROOST_BOARD_LIVE, ROOST_NOW, ROOST_WORK } from "../ui/roostFixture";

const openUrl = vi.fn((_url: string) => Promise.resolve());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => openUrl(url) }));
const roostBoard = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, roostBoard, activitySeen: () => Promise.resolve(), roostTools: () => Promise.resolve([]) } };
});
const { RoostView } = await import("./RoostView");

const handlers = () => ({ onOpen: vi.fn(), onOpenProject: vi.fn(), onOpenJob: vi.fn(), onOpenNeed: vi.fn(), onOpenDone: vi.fn() });
const card = (title: string) => screen.getByRole("listitem", { name: title });
const edge = (title: string) => card(title).querySelector("[data-live-edge]");

beforeEach(() => localStorage.clear());
afterEach(() => vi.useRealTimers());

it("tells live, waiting and idle cards apart in words, and only live ones move", () => {
  render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD_LIVE} at={ROOST_NOW} {...handlers()} />);
  expect(within(card("Search by sowing month")).getByText("Building now")).toBeTruthy();
  expect(card("Search by sowing month").textContent).toContain("Claude Code is building. Editing search.rs, just now");
  expect(within(card("Bigger photos")).getByText("Testing now")).toBeTruthy();
  expect(within(card("New database layout")).getByText("Needs you")).toBeTruthy();
  expect(card("Draft that nobody is on").textContent).toContain("Last commit 3 days ago on claude/40-idle-draft");
  expect(card("Tidy the parser").textContent).toContain("Codex was heard 6 min ago. Roost can't see if it still works. Codex shows its steps once you trust");
  expect(["Search by sowing month", "Bigger photos", "New database layout", "Draft that nobody is on", "Tidy the parser"].map((t) => !!edge(t))).toEqual([true, true, false, false, false]);
});

it("says in the side panel which job is being done, on which branch", async () => {
  render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD_LIVE} at={ROOST_NOW} {...handlers()} />);
  await userEvent.click(within(card("Bigger photos")).getByRole("button", { name: "Bigger photos" }));
  const panel = within(screen.getByRole("dialog", { name: "Task details" }));
  const row = (name: string) => within(panel.getByRole("listitem", { name }));
  expect(row("Builds").getByText("Done")).toBeTruthy();
  expect(row("Tests").getByText("Working now")).toBeTruthy();
  expect(row("Reviews").getByText("Not started")).toBeTruthy();
  const activity = within(panel.getByRole("region", { name: "Activity" }));
  expect(activity.getByText("claude/bigger-photos")).toBeTruthy();
  expect(activity.getByText("Last commit 19 min ago")).toBeTruthy();
});

it("lists recent cards and branches in one place, and opens them", async () => {
  render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD_LIVE} at={ROOST_NOW} {...handlers()} />);
  const list = within(screen.getByRole("region", { name: "Latest activity" }));
  expect(list.getAllByRole("listitem")).toHaveLength(4);
  await userEvent.click(list.getByRole("button", { name: /^Show all/ }));
  await userEvent.click(list.getByRole("button", { name: /Search by sowing month/ }));
  expect(screen.getByRole("dialog", { name: "Task details" })).toBeTruthy();
});

it("narrows the latest activity with the board's filters, and keeps the live marks", async () => {
  render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD_LIVE} at={ROOST_NOW} {...handlers()} />);
  await userEvent.click(screen.getByRole("button", { name: /^Filter/ }));
  await userEvent.click(screen.getByRole("checkbox", { name: "Active now" }));
  await userEvent.keyboard("{Escape}");
  const list = within(screen.getByRole("region", { name: "Latest activity" }));
  expect(list.getAllByRole("listitem").map((i) => /Search by sowing month|Bigger photos/.test(i.textContent ?? ""))).toEqual([true, true]);
  expect(!!edge("Search by sowing month")).toBe(true);
  expect(screen.queryByRole("listitem", { name: "New database layout" })).toBeNull();
});

it("stops showing work as live when the board isn't answered any more", async () => {
  vi.useFakeTimers({ now: ROOST_NOW });
  localStorage.setItem("oh.roostView", "board");
  roostBoard.mockResolvedValue(ROOST_BOARD_LIVE);
  render(<RoostView {...handlers()} />);
  await act(() => vi.advanceTimersByTimeAsync(10));
  expect(edge("Search by sowing month")).toBeTruthy();
  roostBoard.mockRejectedValue(new Error("The database is locked."));
  await act(() => vi.advanceTimersByTimeAsync(3_000));
  expect(edge("Search by sowing month")).toBeTruthy();
  await act(() => vi.advanceTimersByTimeAsync(12_000));
  expect(edge("Search by sowing month")).toBeNull();
  expect(card("Search by sowing month").textContent).toContain("Claude Code was heard");
  roostBoard.mockResolvedValue(ROOST_BOARD_LIVE);
  await act(() => vi.advanceTimersByTimeAsync(2_000));
  expect(edge("Search by sowing month")).toBeTruthy();
});
