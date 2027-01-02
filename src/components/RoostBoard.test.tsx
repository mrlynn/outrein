import { act, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RoostAsk, RoostCard } from "../api";
import { ROOST_ASK, ROOST_ASK_LONG, ROOST_BOARD, ROOST_BOARD_BOTH, ROOST_BOARD_PUSHED, ROOST_BOARD_ASKS, ROOST_PLAN_CODEX, ROOST_COPIES, ROOST_PLAN, ROOST_NOW, ROOST_WORK } from "../ui/roostFixture";
import { canStart, newPull } from "../ui/roostBoard";

const calls = {
  roostFeed: vi.fn(() => Promise.resolve([])),
  roostBoard: vi.fn(),
  roostCardReady: vi.fn((_card: string, _ready: boolean) => Promise.resolve()),
  roostSaveCard: vi.fn((_number: number | null, _title: string, _note: string, _project: string | null) => Promise.resolve(4)),
  roostFinishCard: vi.fn((_number: number, _done: boolean) => Promise.resolve()),
  roostDeleteCard: vi.fn((_number: number) => Promise.resolve()),
  roostStartPlan: vi.fn((_card: string, _job: string) => Promise.resolve(ROOST_PLAN)),
  roostStart: vi.fn((_plan: unknown) => Promise.resolve()),
  roostStop: vi.fn((_card: string) => Promise.resolve()),
  roostCopies: vi.fn(() => Promise.resolve(ROOST_COPIES)),
  roostRemoveCopy: vi.fn((_card: string) => Promise.resolve()),
  roostChooseCrew: vi.fn((_card: string, _job: string, _who: string[]) => Promise.resolve()),
  activitySeen: vi.fn(() => Promise.resolve()),
  roostTools: vi.fn(() => Promise.resolve([])),
  roostGoTo: vi.fn((_source: string, _session: string) => Promise.resolve()),
  roostAnswer: vi.fn((_id: string, _yes: boolean) => Promise.resolve()),
  respondToolCall: vi.fn(() => Promise.resolve()),
};
const openUrl = vi.fn((_url: string) => Promise.resolve());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => openUrl(url) }));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, ...calls } };
});
const { RoostView } = await import("./RoostView");

const handlers = () => ({ onOpen: vi.fn(), onOpenProject: vi.fn(), onOpenJob: vi.fn(), onOpenNeed: vi.fn(), onOpenDone: vi.fn() });
const shown = () => render(<RoostView fixture={ROOST_WORK} board={ROOST_BOARD} at={ROOST_NOW} {...handlers()} />);
const titles = (column: string) => within(screen.getByRole("region", { name: column })).queryAllByRole("listitem").map((c) => c.getAttribute("aria-label"));

beforeEach(() => {
  Object.values(calls).forEach((c) => c.mockClear());
  calls.roostBoard.mockReset().mockResolvedValue(ROOST_BOARD);
  openUrl.mockClear();
  localStorage.clear();
});

describe("Roost's board", () => {
  it("puts each card in its stage, with what needs you on top", () => {
    shown();
    expect(screen.getByRole("heading", { level: 1, name: "Three cards need you" })).toBeTruthy();
    expect(screen.getByText(/^Start with New database layout\./)).toBeTruthy();
    expect(titles("Ready")).toEqual(["Print labels for seed packets", "Page for old letters"]);
    expect(titles("Working")).toEqual(["New database layout", "Spring letter", "Tidy the parser"]);
    expect(screen.getByRole("img", { name: "You say merge. Something is at the gate" })).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "Bigger photos" })).getByRole("img", { name: "By Claude Code and Codex" })).toBeTruthy();
  });

  it("shows the work of several assistants at once, as filter chips that clear one by one", async () => {
    shown();
    await userEvent.click(screen.getByRole("button", { name: /^Filter/ }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Wren" }));
    await userEvent.keyboard("{Escape}");
    expect(titles("Working")).toEqual(["Spring letter"]);
    await userEvent.click(screen.getByRole("button", { name: /^Filter/ }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Codex" }));
    await userEvent.keyboard("{Escape}");
    expect(titles("Working")).toEqual(["Spring letter", "Tidy the parser"]);
    expect(titles("Done")).toEqual(["Smaller fonts"]);
    const chips = within(screen.getByRole("group", { name: "Filters on" }));
    expect(chips.getByRole("button", { name: "Remove filter: Wren" })).toBeTruthy();
    await userEvent.click(chips.getByRole("button", { name: "Remove filter: Codex" }));
    expect(titles("Working")).toEqual(["Spring letter"]);
    await userEvent.click(chips.getByRole("button", { name: "Clear all" }));
    expect(titles("Ideas")).toHaveLength(3);
  });

  it("finds a card by its title or number, also one behind Show all", async () => {
    const more = Array.from({ length: 12 }, (_, i): RoostCard => ({ ...ROOST_BOARD.cards.find((c) => c.id === "you/seeds#32")!, id: `you/seeds#${200 + i}`, number: 200 + i, title: `Idea ${i + 1} for the garden` }));
    render(<RoostView fixture={ROOST_WORK} board={{ ...ROOST_BOARD, cards: [...ROOST_BOARD.cards, ...more] }} at={ROOST_NOW} {...handlers()} />);
    const box = screen.getByRole("searchbox", { name: "Find a card" });
    expect(titles("Ideas")).toHaveLength(8);
    expect(titles("Ideas")).not.toContain("Idea 12 for the garden");
    await userEvent.type(box, "garden IDEA 12");
    expect(titles("Ideas")).toEqual(["Idea 12 for the garden"]);
    expect(titles("Working")).toEqual([]);
    await userEvent.clear(box);
    await userEvent.type(box, "#211");
    expect(titles("Ideas")).toEqual(["Idea 12 for the garden"]);
    await userEvent.clear(box);
    // The number of its pull request finds a card too.
    await userEvent.type(box, "41");
    expect(titles("Checking").filter(Boolean)).toEqual(["Faster search"]);
    await userEvent.clear(box);
    await userEvent.type(box, "garden");
    expect(titles("Ideas").length).toBeGreaterThan(8);
    expect(screen.queryByRole("button", { name: /^Show all/ })).toBeNull();
    await userEvent.type(box, " nowhere");
    expect(screen.getByText("No card has that title or number.")).toBeTruthy();
    await userEvent.type(box, "{Escape}");
    expect(titles("Ideas")).toHaveLength(8);
  });

  it("leaves a hidden project's cards off the board, but still points out what needs the person there", () => {
    const board = { ...ROOST_BOARD, projects: ROOST_BOARD.projects.map((p) => (p.name === "Seed catalog" ? { ...p, hidden: true } : p)) };
    render(<RoostView fixture={ROOST_WORK} board={board} at={ROOST_NOW} {...handlers()} />);
    expect(titles("Working")).not.toContain("New database layout");
    expect(titles("Ideas")).not.toContain("Sowing calendar");
    // "New database layout" and "Faster search" both wait, and both are in the hidden project.
    expect(screen.getByText("2 hidden cards need you.", { exact: false })).toBeTruthy();
  });

  it("keeps the filters on after the board is remounted", async () => {
    const { unmount } = render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Board" }));
    await userEvent.click(await screen.findByRole("button", { name: /^Filter/ }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Codex" }));
    await userEvent.keyboard("{Escape}");
    expect(titles("Working")).not.toContain("New database layout");
    unmount();
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Board" }));
    expect(await screen.findByRole("button", { name: /^Filter, 1 on/ })).toBeTruthy();
    expect(titles("Working")).not.toContain("New database layout");
  });

  it("says on the card what goes on right now, or when it was last heard", () => {
    const text = () => screen.getByRole("listitem", { name: "Tidy the parser" }).textContent;
    const { unmount } = shown();
    expect(text()).toContain("Editing parser.rs, 12 s ago");
    unmount();
    const cards = ROOST_BOARD.cards.map((c): RoostCard => ({ ...c, work: c.work.map((w) => ({ ...w, step: null, stage: "unheard", endedAt: ROOST_NOW - 180_000 })) }));
    render(<RoostView fixture={ROOST_WORK} board={{ ...ROOST_BOARD, cards }} at={ROOST_NOW} {...handlers()} />);
    expect(text()).toContain("Claude Code was heard 3 min ago");
  });

  it("moves an issue to Ready with its button or by dragging, and nothing else", async () => {
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Board" }));
    await userEvent.click(await screen.findByRole("button", { name: "Move to Ready: Sowing calendar" }));
    expect(calls.roostCardReady).toHaveBeenCalledWith("you/seeds#32", true);

    const held = new Map<string, string>();
    const dataTransfer = { setData: (k: string, v: string) => held.set(k, v), getData: (k: string) => held.get(k) ?? "", get types() { return [...held.keys()]; } };
    const drop = (title: string, column: string) => {
      const card = screen.getByRole("listitem", { name: title });
      const to = screen.getByRole("region", { name: column });
      fireEvent.dragStart(card, { dataTransfer });
      const over = createEvent.dragOver(to, { dataTransfer });
      fireEvent(to, over);
      fireEvent.drop(to, { dataTransfer });
      return over.defaultPrevented;
    };
    await waitFor(() => expect(titles("Ideas")).toContain("Sowing calendar"));
    expect(drop("Print labels for seed packets", "Ideas")).toBe(true);
    expect(calls.roostCardReady).toHaveBeenLastCalledWith("you/seeds#33", false);
    expect(drop("Page for old letters", "Working")).toBe(false);
    expect(drop("New database layout", "Ideas")).toBe(true);
    expect(calls.roostCardReady).toHaveBeenCalledTimes(2);
  });

  describe("answering a command on its card", () => {
    const LONG = ROOST_ASK_LONG.ask!.command;
    const asks = (ask: RoostAsk | undefined) => ({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map((c) => ({ ...c, work: c.work.map((w) => (w.id === "c1" ? { ...w, ask } : w)) })) });
    const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
    const card = () => within(screen.getByRole("listitem", { name: "New database layout" }));
    const allow = () => card().getByRole<HTMLButtonElement>("button", { name: "Allow once" });
    const open = async (ask: RoostAsk) => {
      localStorage.setItem("oh.roostView", "board");
      calls.roostBoard.mockResolvedValue(asks(ask));
      render(<RoostView {...handlers()} />);
      await wait(10);
    };
    beforeEach(() => {
      vi.useFakeTimers();
    });
    afterEach(() => {
      vi.restoreAllMocks();
      vi.useRealTimers();
    });

    it("shows it as it would run, and takes only a click, a second after it came", async () => {
      await open(ROOST_ASK.ask!);
      expect(card().getByLabelText("Command").textContent).toBe(ROOST_ASK.ask!.command);
      expect(card().getByText("In /Users/you/code/seed-catalog")).toBeTruthy();
      expect(card().getByText(/^Claude Code says: “Check what/)).toBeTruthy();
      expect(card().queryByText(/^Run npm/)).toBeNull();
      expect(card().queryByRole("button", { name: "Show all" })).toBeNull();
      expect(card().getByRole("button", { name: "Go to it" })).toBeTruthy();
      expect(allow().disabled).toBe(true);
      await wait(1100);
      fireEvent.click(allow(), { detail: 0 });
      expect(calls.roostAnswer).not.toHaveBeenCalled();
      // Another question takes its place: the buttons rest again.
      calls.roostBoard.mockResolvedValue(asks({ ...ROOST_ASK.ask!, id: "q2", command: "git push" }));
      await wait(950);
      expect(card().getByLabelText("Command").textContent).toBe("git push");
      expect(allow().disabled).toBe(true);
      await wait(1000);
      fireEvent.click(allow(), { detail: 1 });
      await wait(10);
      expect(calls.roostAnswer.mock.calls).toEqual([["q2", true]]);
    });

    it("refuses with No", async () => {
      await open(ROOST_ASK.ask!);
      await wait(1100);
      fireEvent.click(card().getByRole("button", { name: "No" }), { detail: 1 });
      await wait(10);
      expect(calls.roostAnswer.mock.calls).toEqual([["q1", false]]);
    });

    it("can't allow a long command before all of it is shown", async () => {
      await open({ ...ROOST_ASK.ask!, command: LONG });
      await wait(1100);
      expect(allow().disabled).toBe(true);
      expect(card().getByText("Show all of it to allow it.")).toBeTruthy();
      fireEvent.click(card().getByRole("button", { name: "Show all" }), { detail: 1 });
      expect(card().queryByRole("button", { name: "Show all" })).toBeNull();
      // Just unfolded, so the rest of it hasn't been read yet.
      expect(allow().disabled).toBe(true);
      await wait(1100);
      fireEvent.click(allow(), { detail: 1 });
      await wait(10);
      expect(calls.roostAnswer.mock.calls).toEqual([["q1", true]]);
    });

    it("rests its buttons when the board moves them, but not when the person scrolls", async () => {
      let top = 400;
      let scroll = 0;
      vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(() => top);
      vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(() => scroll);
      await open(ROOST_ASK.ask!);
      await wait(1100);
      expect(allow().disabled).toBe(false);
      scroll = 120;
      fireEvent.scroll(document);
      await wait(1000);
      expect(allow().disabled).toBe(false);
      // The card above was answered, and this one took its place.
      top = 90;
      await wait(2000);
      expect(allow().disabled).toBe(true);
      await wait(1000);
      expect(allow().disabled).toBe(false);
    });

    it("shows a long command whole in the side panel, to answer there", async () => {
      await open({ ...ROOST_ASK.ask!, command: LONG });
      fireEvent.click(screen.getByRole("button", { name: "New database layout" }));
      await wait(1100);
      const panel = within(screen.getByRole("dialog", { name: "Task details" }));
      expect(panel.getByLabelText("Command").textContent).toBe(LONG);
      expect(panel.queryByRole("button", { name: "Show all" })).toBeNull();
      fireEvent.click(panel.getByRole("button", { name: "Allow once" }), { detail: 1 });
      await wait(10);
      expect(calls.roostAnswer.mock.calls).toEqual([["q1", true]]);
    });

    it("leaves what Roost can't answer to the session", async () => {
      localStorage.setItem("oh.roostView", "board");
      calls.roostBoard.mockResolvedValue(asks(undefined));
      render(<RoostView {...handlers()} />);
      await wait(1100);
      expect(card().queryByRole("button", { name: "Allow once" })).toBeNull();
      expect(card().getByText(/^Run npm/)).toBeTruthy();
      expect(card().getByRole("button", { name: "Go to it" })).toBeTruthy();
    });
  });

  it("answers, goes to a session and opens a pull request from the card", async () => {
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    const card = async (title: string) => within(await screen.findByRole("listitem", { name: title }));
    await userEvent.click((await card("Spring letter")).getByRole("button", { name: "Allow" }));
    expect(calls.respondToolCall).toHaveBeenCalledWith("call-2", "approve");
    await userEvent.click((await card("New database layout")).getByRole("button", { name: "Go to it" }));
    expect(calls.roostGoTo).toHaveBeenCalledWith("claude-code", "c1");
    await userEvent.click((await card("Faster search")).getByRole("button", { name: "Open pull request" }));
    expect(openUrl).toHaveBeenCalledWith("https://github.com/you/repo/pull/41");
    // Today's list isn't asked for while the board is on screen.
    expect(calls.roostFeed).not.toHaveBeenCalled();
  });

  it("chooses several assistants for a column, and starts nothing", async () => {
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    expect(within(await screen.findByRole("listitem", { name: "Print labels for seed packets" })).getByText("Codex builds, Claude Code tests, Grok Bot reviews")).toBeTruthy();
    expect(within(screen.getByRole("listitem", { name: "Page for old letters" })).getByText("Claude Code and Codex build, Codex tests, Grok Bot reviews")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Who reviews here: Grok Bot" }));
    await userEvent.click(screen.getByRole("menuitemcheckbox", { name: "Wren" }));
    expect(calls.roostChooseCrew).toHaveBeenCalledWith("", "review", ["grok-bot", "outrein:wren"]);
    expect(calls.roostGoTo).not.toHaveBeenCalled();
  });

  it("opens a card, chooses who builds it, and copies a task Roost can follow", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Print labels for seed packets" }));
    expect(screen.getByRole("heading", { level: 1, name: "Print labels for seed packets" })).toBeTruthy();
    expect(screen.getByText("Codex will build it")).toBeTruthy();
    const builds = within(screen.getByRole("listitem", { name: "Builds" }));
    await user.click(builds.getByRole("button", { name: "Who builds it: Codex" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Codex" }));
    expect(calls.roostChooseCrew).toHaveBeenLastCalledWith("you/seeds#33", "build", []);
    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: "Copy the task to build it" }));
    const text = await navigator.clipboard.readText();
    expect(text).toContain("`33-print-labels-for-seed-packets`");
    expect(text).toContain("Closes #33");
    // There is nothing to check before the pull request.
    expect(screen.queryByRole("button", { name: "Copy the task to test it" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Back to the board" }));
    await user.click(await screen.findByRole("button", { name: "New database layout" }));
    expect(screen.getByText("Claude Code waits for you")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Copy the task/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Back to the board" }));
    await user.click(await screen.findByRole("button", { name: "Faster search" }));
    await user.click(screen.getByRole("button", { name: "Copy the task to test it" }));
    expect(await navigator.clipboard.readText()).toContain("https://github.com/you/repo/pull/41");
  });

  it("shows what testing and reviewing found, and asks for both in the form it reads", async () => {
    const user = userEvent.setup();
    shown();
    const card = within(screen.getByRole("listitem", { name: "Faster search" }));
    expect(within(card.getByRole("list", { name: "Proof" })).getAllByRole("listitem").map((l) => l.textContent)).toEqual(["Tested", "Review found problems"]);
    await user.click(card.getByRole("button", { name: "Faster search" }));
    const review = within(screen.getByRole("listitem", { name: "Review" }));
    expect(review.getByText(/^By Grok Bot, .* ago$/)).toBeTruthy();
    expect(review.getByText("The index isn't updated when a plant is renamed")).toBeTruthy();
    expect(within(screen.getByRole("list", { name: "Look at this before you merge" })).getByText("It deletes tests")).toBeTruthy();
    expect(screen.getByText("Testing went well")).toBeTruthy();

    const copied = async (job: string) => {
      await user.click(screen.getByRole("button", { name: `Copy the task to ${job} it` }));
      return navigator.clipboard.readText();
    };
    expect(await copied("test")).toContain("<!-- roost:test pass 4c1d2e3 codex -->");
    expect(await copied("review")).toContain("<!-- roost:review fail 4c1d2e3 grok-bot -->");
    // It points at what was found, and doesn't hand on anybody's words.
    const fix = await copied("build");
    expect(fix).toContain("The review: https://github.com/you/repo/pull/41#issuecomment-2");
    expect(fix).not.toContain("Testing:");
    expect(fix).not.toContain("renamed");
  });

  it("doesn't take a result for an older commit as proof", async () => {
    localStorage.setItem("oh.roostView", "board");
    const old = (c: RoostCard) => ({ ...c, pulls: c.pulls.map((p) => ({ ...p, proofs: p.proofs.map((r) => ({ ...r, pass: true, current: false })) })) });
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map(old) });
    render(<RoostView {...handlers()} />);
    const card = within(await screen.findByRole("listitem", { name: "Faster search" }));
    expect(card.getByText("Tested before it changed")).toBeTruthy();
    expect(card.getByText("Reviewed before it changed")).toBeTruthy();
  });

  it("writes a card, and says so when that fails", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "New card" }));
    const dialog = within(screen.getByRole("dialog", { name: "New card" }));
    const add = dialog.getByRole("button", { name: "Add the card" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    await user.type(dialog.getByRole("textbox", { name: /What should be done/ }), " Water butt ");
    await user.type(dialog.getByRole("textbox", { name: "Details" }), "Two of them");
    calls.roostSaveCard.mockRejectedValueOnce(new Error("The disk is full."));
    await user.click(add);
    expect((await dialog.findByRole("alert")).textContent).toBe("The disk is full.");
    await user.click(add);
    expect(calls.roostSaveCard).toHaveBeenLastCalledWith(null, "Water butt", "Two of them", null);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("copies, finishes and deletes a card of your own", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Move to Ready: Share a garden plan by link" }));
    expect(calls.roostCardReady).toHaveBeenCalledWith("roost-3", true);
    await user.click(await screen.findByRole("button", { name: "Share a garden plan by link" }));
    await user.click(screen.getByRole("button", { name: "Copy the task to build it" }));
    const text = await navigator.clipboard.readText();
    expect(text).toContain("It has to print on one sheet.");
    expect(text).toContain("`roost-3-share-a-garden-plan-by-link`");
    expect(text).not.toContain("null");
    await user.click(screen.getByRole("button", { name: "Mark as done" }));
    expect(calls.roostFinishCard).toHaveBeenCalledWith(3, true);
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(calls.roostDeleteCard).not.toHaveBeenCalled();
    await user.click(within(screen.getByRole("dialog", { name: "Delete this card?" })).getByRole("button", { name: "Delete" }));
    expect(calls.roostDeleteCard).toHaveBeenCalledWith(3);
    expect(await screen.findByRole("button", { name: "New card" })).toBeTruthy();
  });

  it("starts Claude Code only after showing what it is told, and again when that changed", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Share a garden plan by link" }));
    await user.click(screen.getByRole("button", { name: "Start Claude Code" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Start Claude Code?" }));
    expect((await dialog.findByRole("region", { name: "What it is told" })).textContent).toBe(ROOST_PLAN.text);
    expect(calls.roostStart).not.toHaveBeenCalled();
    const next = { ...ROOST_PLAN, text: "Something else" };
    calls.roostStart.mockRejectedValueOnce(new Error("The card changed."));
    calls.roostStartPlan.mockResolvedValueOnce(next);
    await user.click(dialog.getByRole("button", { name: "Start Claude Code" }));
    expect(calls.roostStart).toHaveBeenLastCalledWith(ROOST_PLAN);
    expect((await dialog.findByRole("alert")).textContent).toContain("The card changed.");
    await waitFor(() => expect(dialog.getByRole("region", { name: "What it is told" }).textContent).toBe("Something else"));
    await user.click(dialog.getByRole("button", { name: "Start Claude Code" }));
    expect(calls.roostStart).toHaveBeenLastCalledWith(next);
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Start Claude Code?" })).toBeNull());
  });

  it("starts the assistant you chose, and shows the other one's words before it can start", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    calls.roostBoard.mockResolvedValue(ROOST_BOARD_BOTH);
    calls.roostStartPlan.mockResolvedValueOnce(ROOST_PLAN_CODEX);
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Share a garden plan by link" }));
    await user.click(screen.getByRole("button", { name: "Start Codex" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Start Codex?" }));
    expect(calls.roostStartPlan).toHaveBeenLastCalledWith("roost-3", "build", "codex");
    await dialog.findByRole("region", { name: "What it is told" });
    expect(dialog.getByText(/runs commands by itself. Codex locks those commands in/)).toBeTruthy();
    // Nothing of Codex's can be started under the other's name.
    let come: (p: typeof ROOST_PLAN) => void = () => undefined;
    calls.roostStartPlan.mockReturnValueOnce(new Promise((r) => (come = r)));
    await user.click(dialog.getByRole("button", { name: "Claude Code" }));
    expect(calls.roostStartPlan).toHaveBeenLastCalledWith("roost-3", "build", "claude-code");
    expect(dialog.getByRole("button", { name: "Start Claude Code" })).toHaveProperty("disabled", true);
    come(ROOST_PLAN);
    await dialog.findByRole("region", { name: "What it is told" });
    expect(dialog.getByText(/Claude Code locks those commands in/)).toBeTruthy();
    expect(dialog.getByText(/asks you before a command goes further/)).toBeTruthy();
    expect(dialog.queryByText(/Codex locks/)).toBeNull();
    await user.click(dialog.getByRole("button", { name: "Start Claude Code" }));
    expect(calls.roostStart).toHaveBeenLastCalledWith(ROOST_PLAN);
  });

  it("offers Start only on a free card of your own, and Stop only for what it started", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    const begun = { tool: "claude-code" as const, job: "build" as const, session: "60f79f07", folder: "/copy", branch: "outrein/31", running: true };
    const cards = ROOST_BOARD.cards.map((c) => (c.id === "you/seeds#31" ? { ...c, started: begun } : c.id === "you/seeds#33" ? { ...c, mine: false } : c));
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards });
    render(<RoostView {...handlers()} />);
    await screen.findByRole("listitem", { name: "New database layout" });
    expect(screen.getAllByRole("button", { name: /^Start Claude Code/ }).map((b) => b.getAttribute("aria-label"))).toEqual(["Start Claude Code: Page for old letters"]);
    expect(screen.getAllByRole("button", { name: "Stop" })).toHaveLength(1);
    await user.click(within(screen.getByRole("listitem", { name: "New database layout" })).getByRole("button", { name: "Stop" }));
    expect(calls.roostStop).toHaveBeenCalledWith("60f79f07");
  });

  it("starts a test of your own pull request, and of nobody else's", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    const other = (c: (typeof ROOST_BOARD.cards)[number]) => ({ ...c, pulls: c.pulls.map((p) => ({ ...p, mine: false })) });
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map((c) => (c.id === "you/site#88" ? other(c) : c)) });
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Bigger photos" }));
    expect(screen.queryByRole("button", { name: /^Start Claude Code/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Back to the board" }));
    await user.click(screen.getByRole("button", { name: "Faster search" }));
    expect(screen.getAllByRole("button", { name: /^Start Claude Code/ }).map((b) => b.getAttribute("aria-label"))).toEqual(["Start Claude Code to test it", "Start Claude Code to review it"]);
    const plan = { ...ROOST_PLAN, card: "you/seeds#28", job: "test" as const };
    calls.roostStartPlan.mockResolvedValueOnce(plan);
    await user.click(screen.getByRole("button", { name: "Start Claude Code to test it" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Start Claude Code to test it?" }));
    expect(calls.roostStartPlan).toHaveBeenLastCalledWith("you/seeds#28", "test", "claude-code");
    expect(dialog.getByText(/The comment comes from your GitHub account/)).toBeTruthy();
    await dialog.findByRole("region", { name: "What it is told" });
    await user.click(dialog.getByRole("button", { name: "Start Claude Code" }));
    expect(calls.roostStart).toHaveBeenLastCalledWith(plan);
  });

  it("sends one back only when the newest commit has problems", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await screen.findByRole("listitem", { name: "Faster search" });
    expect(screen.getAllByRole("button", { name: /^Send it back/ }).map((b) => b.getAttribute("aria-label"))).toEqual(["Send it back: Faster search"]);
    const plan = { ...ROOST_PLAN, card: "you/seeds#28", job: "fix" as const };
    calls.roostStartPlan.mockResolvedValueOnce(plan);
    await user.click(screen.getByRole("button", { name: "Send it back: Faster search" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Start Claude Code to fix it?" }));
    expect(calls.roostStartPlan).toHaveBeenLastCalledWith("you/seeds#28", "fix", "claude-code");
    expect(calls.roostStart).not.toHaveBeenCalled();
    await dialog.findByRole("region", { name: "What it is told" });
    await user.click(dialog.getByRole("button", { name: "Start Claude Code" }));
    expect(calls.roostStart).toHaveBeenLastCalledWith(plan);
  });

  it("offers no fix for what was found in an older commit", async () => {
    localStorage.setItem("oh.roostView", "board");
    const older = (c: (typeof ROOST_BOARD.cards)[number]) => ({ ...c, pulls: c.pulls.map((p) => ({ ...p, proofs: p.proofs.map((r) => ({ ...r, current: false })) })) });
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map(older) });
    render(<RoostView {...handlers()} />);
    await screen.findByRole("listitem", { name: "Faster search" });
    expect(screen.queryByRole("button", { name: /^Send it back/ })).toBeNull();
  });

  it("leads back to a test that ended without a result", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    const begun = { tool: "claude-code" as const, job: "test" as const, session: "60f79f07", folder: "/copy", branch: "outrein/test-pull-41", running: false };
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map((c) => (c.id === "you/seeds#28" ? { ...c, started: begun } : c)) });
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Faster search" }));
    expect(screen.getByText(/Claude Code was started to test it/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Open its session" }));
    expect(calls.roostGoTo).toHaveBeenCalledWith("claude-code", "60f79f07");
  });

  it("removes a copy only after a question, and says why when it can't", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    const begun = { tool: "claude-code" as const, job: "build" as const, session: "60f79f07", folder: "/copy", branch: "outrein/roost-3", running: false };
    calls.roostBoard.mockResolvedValue({ ...ROOST_BOARD, cards: ROOST_BOARD.cards.map((c) => (c.id === "roost-3" ? { ...c, started: begun } : c)) });
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Share a garden plan by link" }));
    await user.click(screen.getByRole("button", { name: "Remove the copy on outrein/roost-3" }));
    const dialog = within(screen.getByRole("dialog", { name: "Remove this copy?" }));
    expect(calls.roostRemoveCopy).not.toHaveBeenCalled();
    calls.roostRemoveCopy.mockRejectedValueOnce(new Error("Claude Code is at work there."));
    await user.click(dialog.getByRole("button", { name: "Remove" }));
    expect(calls.roostRemoveCopy).toHaveBeenLastCalledWith("/copy");
    expect((await dialog.findByRole("alert")).textContent).toContain("at work there");
    await user.click(dialog.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Remove this copy?" })).toBeNull());
  });

  it("lists every copy under Connections, and keeps one with unsaved work", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Connections" }));
    const list = within(await screen.findByRole("region", { name: "Copies of your projects" }));
    const [free, kept] = list.getAllByRole("button", { name: /^Remove the copy/ }) as HTMLButtonElement[];
    expect([free.disabled, kept.disabled]).toEqual([false, true]);
    expect(list.getByText(/2 files there aren't committed/)).toBeTruthy();
    // Settled in another window.
    calls.roostCopies.mockResolvedValueOnce(ROOST_COPIES.map((c) => ({ ...c, unsaved: null })));
    act(() => void window.dispatchEvent(new Event("focus")));
    await waitFor(() => expect(kept.disabled).toBe(false));
    calls.roostCopies.mockResolvedValueOnce([]);
    await user.click(free);
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
    expect(calls.roostRemoveCopy).toHaveBeenCalledWith(ROOST_COPIES[0].folder);
    await waitFor(() => expect(screen.queryByRole("region", { name: "Copies of your projects" })).toBeNull());
  });

  it("shows a branch without a pull request, and opens GitHub's form for one", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    calls.roostBoard.mockResolvedValue(ROOST_BOARD_PUSHED);
    render(<RoostView {...handlers()} />);
    const card = within(await screen.findByRole("listitem", { name: "Warn when seeds get old" }));
    expect(titles("Working")).toContain("Warn when seeds get old");
    expect(card.getByText(/^No pull request yet\. The last commit on claude\/36-warn-when-seeds-get-old was .+ ago\.$/)).toBeTruthy();
    // Somebody is on it already.
    expect(card.queryByRole("button", { name: /^Start/ })).toBeNull();
    await user.click(card.getByRole("button", { name: "Make a pull request: Warn when seeds get old" }));
    const to = new URL(openUrl.mock.calls[0][0]);
    expect(to.origin + to.pathname).toBe("https://github.com/you/seeds/compare/main...claude/36-warn-when-seeds-get-old");
    expect(Object.fromEntries(to.searchParams)).toEqual({ quick_pull: "1", title: "Warn when seeds get old", body: "Closes #36" });
    await user.click(card.getByRole("button", { name: "Warn when seeds get old" }));
    expect(screen.getByText("Its branch is on GitHub, without a pull request yet")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Copy the task to build it" }));
    const text = await navigator.clipboard.readText();
    expect(text).toContain("`claude/36-warn-when-seeds-get-old` of you/seeds");
    expect(text).toContain("Closes #36");
  });

  it("shows the question an assistant in the cloud waits with, and gives it to nobody else", async () => {
    const user = userEvent.setup();
    localStorage.setItem("oh.roostView", "board");
    calls.roostBoard.mockResolvedValue(ROOST_BOARD_ASKS);
    render(<RoostView {...handlers()} />);
    const card = within(await screen.findByRole("listitem", { name: "Warn when seeds get old" }));
    expect(screen.getByRole("heading", { name: "Four cards need you" })).toBeTruthy();
    expect(card.getByText(/^Claude waits for your answer/)).toBeTruthy();
    expect(card.getByText(/Should it warn a year before/)).toBeTruthy();
    await user.click(card.getByRole("button", { name: "See the question" }));
    expect(openUrl).toHaveBeenCalledWith("https://github.com/you/repo/pull/44#issuecomment-1");
    await user.click(card.getByRole("button", { name: "Warn when seeds get old" }));
    await user.click(screen.getByRole("button", { name: "Copy the task to build it" }));
    const text = await navigator.clipboard.readText();
    expect(text).not.toContain("a year before");
    expect(text).toContain("<!-- roost:status waiting YOUR-NAME -->");
  });

  it("goes on with a card whose branch Roost's own session pushed, and keeps the note out of the link", () => {
    const own = ROOST_BOARD.cards.find((c) => c.id === "roost-3")!;
    const at = { repo: "you/seeds", base: "main", name: "outrein/roost-3-labels", at: ROOST_NOW };
    const card: RoostCard = { ...own, note: "Only for me & you", column: "working", branches: [at], started: { tool: "claude-code", job: "build", session: "aaaaaaaa", folder: "/c", branch: at.name, running: false } };
    expect(canStart(ROOST_BOARD, card)).toBe(true);
    expect(canStart(ROOST_BOARD, { ...card, branches: [{ ...at, name: "cursor/roost-3-labels" }] })).toBe(false);
    const to = new URL(newPull({ ...card, title: "Peas & beans #1" }, at));
    expect(to.searchParams.get("title")).toBe("Peas & beans #1");
    expect(to.searchParams.get("body")).toBe("For card roost-3");
    expect(to.href).not.toContain("Only");
  });

  it("says why there are no issues, and when it can't look", async () => {
    localStorage.setItem("oh.roostView", "board");
    calls.roostBoard.mockResolvedValue({ github: "off", cards: [], crew: [], choices: [], projects: [], canStart: [] });
    const { unmount } = render(<RoostView {...handlers()} />);
    expect(await screen.findByText(/once you show GitHub/)).toBeTruthy();
    unmount();
    calls.roostBoard.mockRejectedValue(new Error("The database is locked."));
    render(<RoostView {...handlers()} />);
    expect((await screen.findByRole("alert")).textContent).toContain("The database is locked.");
    expect(screen.queryByText("Nothing needs you")).toBeNull();
  });
});
