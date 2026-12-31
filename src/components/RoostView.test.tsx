import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EMPTY_FEED } from "../ui/activityFeed";
import { ROOST_NOW, ROOST_WORK } from "../ui/roostFixture";

const calls = {
  roostFeed: vi.fn(),
  activitySeen: vi.fn(() => Promise.resolve()),
  activityFeed: vi.fn(() => Promise.resolve(EMPTY_FEED)),
  respondToolCall: vi.fn(() => Promise.resolve()),
};
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, ...calls } };
});
const { RoostView } = await import("./RoostView");

const handlers = () => ({ onOpen: vi.fn(), onOpenProject: vi.fn(), onOpenJob: vi.fn(), onOpenNeed: vi.fn(), onOpenDone: vi.fn() });
const fixed = { fixture: ROOST_WORK, at: ROOST_NOW };

beforeEach(() => Object.values(calls).forEach((c) => c.mockClear()));

describe("Roost", () => {
  it("lists what needs you with the longest wait first", () => {
    render(<RoostView {...fixed} {...handlers()} />);
    expect(screen.getByRole("heading", { level: 1, name: "Three things need you" })).toBeTruthy();
    const rows = within(screen.getByRole("region", { name: "Needs you" })).getAllByRole("listitem");
    expect(rows.map((r) => r.getAttribute("aria-label"))).toEqual(["New database layout", "Spring letter", "Dream Journal"]);
    expect(within(rows[0]).getByText("42 min")).toBeTruthy();
    expect(within(rows[2]).queryByRole("button", { name: "Allow" })).toBeNull();
  });

  it("shows only what one assistant needs, and everything again on a second click", async () => {
    render(<RoostView {...fixed} {...handlers()} />);
    const wren = screen.getByRole("button", { name: /^Wren/ });
    await userEvent.click(wren);
    expect(wren.getAttribute("aria-pressed")).toBe("true");
    const needs = screen.getByRole("region", { name: "Needs you" });
    expect(within(needs).getAllByRole("listitem")).toHaveLength(1);
    await userEvent.click(wren);
    expect(within(needs).getAllByRole("listitem")).toHaveLength(3);
  });

  it("opens work and projects from the day", async () => {
    const did = handlers();
    render(<RoostView {...fixed} {...did} />);
    await userEvent.click(screen.getByRole("button", { name: /^Faster search, finished/ }));
    expect(did.onOpen.mock.calls[0][0].id).toBe("f1");
    await userEvent.click(screen.getByRole("button", { name: "Seed catalog" }));
    expect(did.onOpenProject).toHaveBeenCalledWith("p1");
  });

  it("answers in place, and says what was answered", async () => {
    calls.roostFeed.mockResolvedValue(ROOST_WORK);
    render(<RoostView {...handlers()} />);
    const row = await screen.findByRole("listitem", { name: "Spring letter" });
    calls.roostFeed.mockResolvedValue(ROOST_WORK.filter((w) => w.id !== "w1"));
    await userEvent.click(within(row).getByRole("button", { name: "Deny" }));
    expect(calls.respondToolCall).toHaveBeenCalledWith("call-2", "deny");
    expect((await screen.findByText("Denied: Spring letter")).getAttribute("role")).toBe("status");
    expect(screen.queryByRole("listitem", { name: "Spring letter" })).toBeNull();
  });

  it("says when it can't look, instead of saying the day is quiet", async () => {
    calls.roostFeed.mockRejectedValue(new Error("The database is locked."));
    render(<RoostView {...handlers()} />);
    expect((await screen.findByRole("alert")).textContent).toContain("The database is locked.");
    expect(screen.queryByText("A quiet day so far")).toBeNull();
    expect(screen.queryByText("Nothing needs you")).toBeNull();
  });

  it("doesn't look while it is hidden", () => {
    render(<RoostView active={false} {...handlers()} />);
    expect(calls.roostFeed).not.toHaveBeenCalled();
  });

  it("goes to the full list and back", async () => {
    calls.roostFeed.mockResolvedValue([]);
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "All activity" }));
    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Back to Roost" }));
    await waitFor(() => expect(screen.getByText("A quiet day so far")).toBeTruthy());
  });
});
