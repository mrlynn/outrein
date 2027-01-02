import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RoostBoard } from "../api";
import { ROOST_ASK_REMEMBER, ROOST_BOARD_LIVE, ROOST_BOARD_TABLE, ROOST_NOW, ROOST_WORK } from "../ui/roostFixture";
import { NO_FILTERS, filtered } from "../ui/roostBoard";
import { looseFor } from "../ui/roostLive";
import { HEADS, rows, sorted } from "../ui/roostTable";
import { RoostView } from "./RoostView";

const calls = vi.hoisted(() => ({ board: vi.fn(), feed: vi.fn(), remember: vi.fn(async () => {}) }));
vi.mock("../api", async (original) => {
  const real = await original<typeof import("../api")>();
  return { ...real, api: { ...real.api, roostBoard: calls.board, roostFeed: calls.feed, roostRememberAndAnswer: calls.remember, activitySeen: async () => {}, roostProjects: async () => [], roostTools: async () => [] } };
});

const handlers = () => ({ onOpen: vi.fn(), onOpenProject: vi.fn(), onOpenJob: vi.fn(), onOpenNeed: vi.fn(), onOpenDone: vi.fn() });
const shown = (board: RoostBoard = ROOST_BOARD_TABLE) => render(<RoostView fixture={ROOST_WORK} board={board} table at={ROOST_NOW} {...handlers()} />);
const names = () => screen.getAllByRole("rowheader").map((c) => c.textContent);
const row = (title: string) => screen.getByRole("rowheader", { name: title }).closest("tr")!;
const head = (name: string) => screen.getByRole("columnheader", { name });

beforeEach(() => {
  localStorage.clear();
  calls.board.mockReset().mockResolvedValue(ROOST_BOARD_TABLE);
  calls.feed.mockReset().mockResolvedValue([]);
});
afterEach(cleanup);

describe("Roost's table", () => {
  it("has every card of the board in the same stage, and the branches without one", () => {
    shown();
    for (const c of ROOST_BOARD_TABLE.cards) expect(within(row(c.title)).getAllByRole("cell")[0].textContent).toMatch(new RegExp(`^${c.column}`, "i"));
    expect(names()).toHaveLength(ROOST_BOARD_TABLE.cards.length + 2);
    expect(row("darker-footer").textContent).toContain("No card");
  });

  it("puts what needs you first, then live work, then the latest activity, and unknown times last", () => {
    shown();
    const all = names();
    const waiting = all.filter((n) => row(n!).hasAttribute("data-waits"));
    expect(all.slice(0, waiting.length)).toEqual(waiting);
    expect(waiting[0]).toBe("Faster search");
    expect(all.slice(waiting.length, waiting.length + 2).sort()).toEqual(["Bigger photos", "Search by sowing month"]);
    expect(row(all.at(-1)!).textContent).toContain("None seen");
  });

  it("sorts by mouse and keyboard, says so, and goes back", async () => {
    shown();
    const usual = names();
    await userEvent.click(within(head("Card")).getByRole("button"));
    expect(head("Card").getAttribute("aria-sort")).toBe("ascending");
    expect(screen.getByText("Sorted by card, ascending.").getAttribute("role")).toBe("status");
    const up = names();
    expect(up[0]).toBe("Bigger photos");
    within(head("Card")).getByRole("button").focus();
    await userEvent.keyboard("{Enter}");
    expect(head("Card").getAttribute("aria-sort")).toBe("descending");
    expect(names()).toEqual([...up].reverse());
    await userEvent.click(screen.getByRole("button", { name: "Needs you first" }));
    expect(head("Card").getAttribute("aria-sort")).toBeNull();
    expect(names()).toEqual(usual);
  });

  it("keeps what nobody knows last in both directions, for every column", () => {
    const all = rows(ROOST_BOARD_TABLE, ROOST_BOARD_TABLE.cards, ROOST_BOARD_TABLE.branches, ROOST_NOW);
    for (const { key } of HEADS) for (const dir of ["asc", "desc"] as const) expect(sorted(all, { key, dir })).toHaveLength(all.length);
    for (const dir of ["asc", "desc"] as const) {
      const pulls = sorted(all, { key: "pull", dir }).map((r) => r.pull?.number ?? null);
      expect(pulls.indexOf(null)).toBe(pulls.filter((n) => n !== null).length);
      expect(sorted(all, { key: "stage", dir }).slice(-2).every((r) => !r.card)).toBe(true);
    }
  });

  it("shares the filters and the search with the board", async () => {
    render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD_LIVE} at={ROOST_NOW} {...handlers()} />);
    await userEvent.type(screen.getByRole("searchbox", { name: "Find a card" }), "search");
    await userEvent.click(screen.getByRole("button", { name: "Table" }));
    expect(names().sort()).toEqual(["Faster search", "Search by sowing month", "Search ignores accents"]);
    await userEvent.clear(screen.getByRole("searchbox", { name: "Find a card" }));
    await userEvent.click(screen.getByRole("button", { name: /^Filter/ }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Checking" }));
    await userEvent.keyboard("{Escape}");
    const f = { ...NO_FILTERS, stages: ["checking" as const] };
    expect(names().sort()).toEqual(filtered(ROOST_BOARD_LIVE, ROOST_BOARD_LIVE.cards, f, ROOST_NOW).map((c) => c.title).sort());
    expect(looseFor(ROOST_BOARD_LIVE, f, "", ROOST_NOW)).toEqual([]);
  });

  it("opens the same panel, and gives the focus back to the row", async () => {
    shown();
    const title = within(row("Sowing calendar")).getByRole("button");
    await userEvent.click(title);
    const panel = screen.getByRole("dialog", { name: "Task details" });
    await userEvent.click(within(panel).getByRole("button", { name: "Back to the table" }));
    await vi.waitFor(() => expect(document.activeElement).toBe(title));
  });

  it("shows a waiting command in its row", () => {
    shown();
    const mine = within(row("New database layout"));
    expect(mine.getByLabelText("Command").textContent).toContain("npm run migrate");
    expect(mine.getByRole("button", { name: "Allow once" })).toBeTruthy();
  });

  it("remembers a command from its row, in the scope that was chosen", async () => {
    localStorage.setItem("oh.roostView", "table");
    calls.board.mockResolvedValue({ ...ROOST_BOARD_TABLE, cards: ROOST_BOARD_TABLE.cards.map((c) => (c.id === "you/seeds#31" ? { ...c, work: [ROOST_ASK_REMEMBER] } : c)) });
    render(<RoostView {...handlers()} />);
    await screen.findByRole("table", { name: "All work" });
    const always = within(row("New database layout")).getByRole<HTMLButtonElement>("button", { name: "Always allow…" });
    await vi.waitFor(() => expect(always.disabled).toBe(false), { timeout: 2000 });
    await userEvent.click(always);
    await userEvent.click(within(row("New database layout")).getByRole("button", { name: "This project" }));
    expect(calls.remember).toHaveBeenCalledWith(ROOST_ASK_REMEMBER.ask!.id, "project");
  });

  it("doesn't call a finished card untested when nobody knows", () => {
    shown();
    expect(row("Search ignores accents").textContent).toContain("Not known");
    expect(row("Search ignores accents").textContent).not.toContain("Not started");
  });

  it("comes back with the same view and order, and keeps both and the focus through an update", async () => {
    localStorage.setItem("oh.roostView", "table");
    localStorage.setItem("oh.roostSort", JSON.stringify({ key: "title", dir: "asc" }));
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<RoostView {...handlers()} />);
      await screen.findByRole("table", { name: "All work" });
      expect(names()[0]).toBe("Bigger photos");
      const title = within(row("Sowing calendar")).getByRole("button");
      title.focus();
      const first = { ...ROOST_BOARD_TABLE.cards[0], id: "you/seeds#99", number: 99, title: "A new one" };
      calls.board.mockResolvedValue({ ...ROOST_BOARD_TABLE, cards: [...ROOST_BOARD_TABLE.cards, first] });
      await vi.advanceTimersByTimeAsync(2100);
      expect(names()[0]).toBe("A new one");
      expect(head("Card").getAttribute("aria-sort")).toBe("ascending");
      expect(document.activeElement).toBe(title);
    } finally {
      vi.useRealTimers();
    }
  });
});
