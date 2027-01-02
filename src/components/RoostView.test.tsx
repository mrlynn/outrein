import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RoostBoard as Board, RoostTool } from "../api";
import { EMPTY_FEED } from "../ui/activityFeed";
import { ROOST_ASK, ROOST_ASK_CODEX, ROOST_ASK_REMEMBER, ROOST_NOW, ROOST_OUTSIDE, ROOST_TOOLS_ANSWERS, ROOST_TOOLS_MIXED, ROOST_TOOLS_NEW, ROOST_WORK } from "../ui/roostFixture";

const calls = {
  roostFeed: vi.fn(),
  activitySeen: vi.fn(() => Promise.resolve()),
  activityFeed: vi.fn(() => Promise.resolve(EMPTY_FEED)),
  roostTools: vi.fn(() => Promise.resolve([] as RoostTool[])),
  roostSetTool: vi.fn((_id: string, _on: boolean) => Promise.resolve()),
  roostSetAlerts: vi.fn((_id: string, _on: boolean) => Promise.resolve()),
  roostSetAnswers: vi.fn((_id: string, _on: boolean) => Promise.resolve()),
  roostAnswer: vi.fn((_id: string, _yes: boolean) => Promise.resolve()),
  roostRememberAndAnswer: vi.fn((_id: string, _scope: string) => Promise.resolve()),
  roostNotesFolder: vi.fn(() => Promise.resolve("/data/roost/notes")),
  roostProjects: vi.fn(() => Promise.resolve([] as Board["projects"])),
  roostHideProject: vi.fn((_id: string, _hidden: boolean) => Promise.resolve()),
  roostGoTo: vi.fn((_source: string, _session: string) => Promise.resolve()),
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
const fixed = { fixture: ROOST_WORK, at: ROOST_NOW };

beforeEach(() => Object.values(calls).forEach((c) => c.mockClear()));

// The day of the made-up work, so that it is still today's.
beforeEach(() => void vi.useFakeTimers({ toFake: ["Date"], now: ROOST_NOW }));
afterEach(() => void vi.useRealTimers());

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

  it("shows what each assistant does right now, and keeps that up to date", async () => {
    vi.useFakeTimers({ now: ROOST_NOW });
    try {
      const busy = ROOST_OUTSIDE.find((w) => w.id === "c2")!;
      calls.roostFeed.mockResolvedValue([busy]);
      render(<RoostView {...handlers()} />);
      await act(() => vi.advanceTimersByTimeAsync(10));
      const row = () => within(screen.getByRole("region", { name: "Working now" })).getByRole("listitem", { name: "Tidy the parser" });
      expect(row().textContent).toContain("Editing parser.rs, 12 s ago");
      calls.roostFeed.mockResolvedValue([{ ...busy, step: { text: "Running a command", at: ROOST_NOW + 1000 } }]);
      await act(() => vi.advanceTimersByTimeAsync(1600));
      expect(row().textContent).toContain("Running a command, just now");
      calls.roostFeed.mockResolvedValue([{ ...busy, step: null }]);
      await act(() => vi.advanceTimersByTimeAsync(1600));
      expect(row().textContent).toContain("Working on it");
      calls.roostFeed.mockResolvedValue([{ ...busy, step: null, stage: "finished", endedAt: ROOST_NOW }]);
      await act(() => vi.advanceTimersByTimeAsync(1600));
      expect(screen.queryByRole("region", { name: "Working now" })).toBeNull();
    } finally {
      vi.useRealTimers();
    }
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

  it("goes to a Claude Code session, and says why when it can't", async () => {
    calls.roostFeed.mockResolvedValue(ROOST_OUTSIDE);
    calls.roostGoTo.mockRejectedValueOnce(new Error("That session isn't open any more."));
    const did = handlers();
    render(<RoostView {...did} />);
    const row = await screen.findByRole("listitem", { name: "Session in seed-catalog" });
    expect(within(row).queryByRole("button", { name: "Allow" })).toBeNull();
    await userEvent.click(within(row).getByRole("button", { name: "Go to it" }));
    expect(calls.roostGoTo).toHaveBeenCalledWith("claude-code", "c1");
    expect((await screen.findByRole("alert")).textContent).toContain("isn't open any more");
    expect(did.onOpen).not.toHaveBeenCalled();
    // A finished session has nowhere to go, so it isn't a button.
    expect(screen.queryByRole("button", { name: /^Session in weather-station/ })).toBeNull();
    expect(screen.getByRole("img", { name: /^Session in weather-station, finished/ })).toBeTruthy();
  });

  it("opens a pull request on GitHub", async () => {
    calls.roostFeed.mockResolvedValue(ROOST_OUTSIDE);
    render(<RoostView {...handlers()} />);
    const row = await screen.findByRole("listitem", { name: "Search answers in 40 ms" });
    await userEvent.click(within(row).getByRole("button", { name: "Open" }));
    expect(openUrl).toHaveBeenCalledWith("https://github.com/you/repo/pull/g1");
    expect(calls.roostGoTo).not.toHaveBeenCalled();
  });

  it("adds a tool only when asked to, and can take it away", async () => {
    const [claude, codex] = ROOST_TOOLS_NEW;
    calls.roostFeed.mockResolvedValue([]);
    calls.roostTools.mockResolvedValue([claude, codex]);
    render(<RoostView {...handlers()} />);
    const yes = await screen.findByRole("button", { name: "Show Claude Code" });
    expect(screen.getByRole("button", { name: "Show Codex" })).toBeTruthy();
    expect(calls.roostSetTool).not.toHaveBeenCalled();
    calls.roostSetTool.mockRejectedValueOnce(new Error("Claude Code said no."));
    calls.roostTools.mockResolvedValue([{ ...claude, choice: "on" }, codex]);
    await userEvent.click(yes);
    expect((await screen.findByRole("alert")).textContent).toContain("Claude Code said no.");
    expect(screen.getByRole("button", { name: "Add the plugin" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Connections" }));
    calls.roostTools.mockResolvedValue([{ ...claude, choice: "off" }, codex]);
    await userEvent.click(screen.getByRole("button", { name: "Turn off Claude Code" }));
    expect(calls.roostSetTool.mock.calls).toEqual([["claude-code", true], ["claude-code", false]]);
    expect(await screen.findByText(/^Turned off\. Nothing from it is read/)).toBeTruthy();
  });

  it("lists every source under Connections, and turns off a tool that joined by itself", async () => {
    calls.roostFeed.mockResolvedValue([]);
    calls.roostTools.mockResolvedValue(ROOST_TOOLS_MIXED.map((t) => ({ ...t, choice: t.id === "robin" ? "on" : t.choice })));
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connections" }));
    const row = (name: string) => within(screen.getByRole("listitem", { name }));
    expect(row("Claude Code").getByText(/^Claude Code is shown\. Last heard/)).toBeTruthy();
    expect(row("Claude Code").queryByRole("list", { name: "Set up Claude Code" })).toBeNull();
    expect(row("Codex").getByRole("list", { name: "Set up Codex" }).textContent).toContain("trust them");
    // It can't be turned on before gh is there.
    expect(row("GitHub").queryByRole("button")).toBeNull();
    await userEvent.click(row("Robin").getByRole("button", { name: "Turn off Robin" }));
    expect(calls.roostSetTool).toHaveBeenCalledWith("robin", false);
    await userEvent.click(screen.getByRole("button", { name: "Back to Roost" }));
    expect(screen.getByText("A quiet day so far")).toBeTruthy();
  });

  it("hides a project under Connections, and brings it back", async () => {
    calls.roostFeed.mockResolvedValue([]);
    calls.roostProjects.mockResolvedValue([{ id: "p1", name: "Garden", hidden: false }, { id: "p2", name: "Site", hidden: true }]);
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connections" }));
    await screen.findByRole("listitem", { name: "Garden" });
    const row = (name: string) => within(screen.getByRole("listitem", { name }));
    expect(row("Garden").getByRole("switch", { name: "Shown" })).toBeTruthy();
    expect(row("Site").getByRole("switch", { name: "Hidden" })).toBeTruthy();
    await userEvent.click(row("Garden").getByRole("switch"));
    expect(calls.roostHideProject).toHaveBeenCalledWith("p1", true);
    await userEvent.click(row("Site").getByRole("switch"));
    expect(calls.roostHideProject).toHaveBeenCalledWith("p2", false);
  });

  it("lets the person choose which tools may notify, and says when notifications are off", async () => {
    calls.roostFeed.mockResolvedValue([]);
    calls.roostProjects.mockResolvedValue([]);
    calls.roostTools.mockResolvedValue(ROOST_TOOLS_MIXED);
    render(<RoostView {...handlers()} />);
    await userEvent.click(await screen.findByRole("button", { name: "Connections" }));
    expect(screen.getAllByRole("switch")).toHaveLength(1);
    expect(screen.queryByText(/Notifications are off/)).toBeNull();
    await userEvent.click(screen.getByRole("switch", { name: "Notify me when Claude Code waits for me" }));
    expect(calls.roostSetAlerts.mock.calls).toEqual([["claude-code", false]]);
    await userEvent.click(screen.getByRole("button", { name: "Back to Roost" }));
    localStorage.setItem("outrein.notifyWhenDone", "false");
    await userEvent.click(screen.getByRole("button", { name: "Connections" }));
    expect(screen.getByText(/Notifications are off/)).toBeTruthy();
    localStorage.removeItem("outrein.notifyWhenDone");
  });

  it("copies instructions that name this Mac's folder", async () => {
    const user = userEvent.setup();
    calls.roostFeed.mockResolvedValue([]);
    calls.roostTools.mockResolvedValue([]);
    render(<RoostView {...handlers()} />);
    await user.click(await screen.findByRole("button", { name: "Connections" }));
    await screen.findByText("Notes go in /data/roost/notes");
    await user.click(screen.getByRole("button", { name: "Copy the instructions" }));
    expect(await screen.findByText(/^Copied\./)).toBeTruthy();
    expect(await navigator.clipboard.readText()).toContain("/data/roost/notes");
  });

  it("says that Codex wants its hooks reviewed until it has been heard", async () => {
    const on: RoostTool = { ...ROOST_TOOLS_NEW[1], choice: "on", plugin: true };
    calls.roostFeed.mockResolvedValue([]);
    calls.roostTools.mockResolvedValue([on]);
    const { unmount } = render(<RoostView {...handlers()} />);
    expect(await screen.findByText(/asks you to review Outrein's hooks/)).toBeTruthy();
    unmount();
    calls.roostTools.mockResolvedValue([{ ...on, heard: true }]);
    render(<RoostView {...handlers()} />);
    await waitFor(() => expect(screen.queryByText(/asks you to review/)).toBeNull());
    await userEvent.click(screen.getByRole("button", { name: "Connections" }));
    expect(await screen.findByText("Codex is shown.")).toBeTruthy();
  });

  describe("answering Claude Code", () => {
    const allow = () => screen.getByRole<HTMLButtonElement>("button", { name: "Allow once" });

    it("shows the whole command, and takes only a click, a second after it came", async () => {
      vi.useFakeTimers();
      try {
        calls.roostFeed.mockResolvedValue([ROOST_ASK]);
        render(<RoostView {...handlers()} />);
        await act(() => vi.advanceTimersByTimeAsync(10));
        expect(screen.getByLabelText("Command").textContent).toBe(ROOST_ASK.ask!.command);
        expect(screen.getByText("In /Users/you/code/seed-catalog")).toBeTruthy();
        expect(screen.getByText(/^Claude Code says: “Check what/)).toBeTruthy();
        expect(screen.getByRole("button", { name: "Go to it" })).toBeTruthy();
        expect(allow().disabled).toBe(true);
        await act(() => vi.advanceTimersByTimeAsync(1100));
        // Enter and Space arrive as a click without a pointer.
        fireEvent.click(allow(), { detail: 0 });
        expect(calls.roostAnswer).not.toHaveBeenCalled();
        expect(screen.getByText(/With the keyboard, answer in Claude Code/)).toBeTruthy();
        // Another question takes its place: the buttons rest again.
        calls.roostFeed.mockResolvedValue([{ ...ROOST_ASK, ask: { ...ROOST_ASK.ask!, id: "q2", command: "git push" } }]);
        await act(() => vi.advanceTimersByTimeAsync(1500));
        expect(screen.getByLabelText("Command").textContent).toBe("git push");
        expect(allow().disabled).toBe(true);
        await act(() => vi.advanceTimersByTimeAsync(1000));
        fireEvent.click(allow(), { detail: 1 });
        await act(() => vi.advanceTimersByTimeAsync(10));
        expect(calls.roostAnswer.mock.calls).toEqual([["q2", true]]);
        expect(screen.getByText(`Allowed once: ${ROOST_ASK.title}`)).toBeTruthy();
      } finally {
        vi.useRealTimers();
      }
    });

    it("says when an answer came too late", async () => {
      calls.roostFeed.mockResolvedValue([ROOST_ASK]);
      calls.roostAnswer.mockRejectedValueOnce("That was already answered.");
      render(<RoostView {...handlers()} />);
      const no = await screen.findByRole<HTMLButtonElement>("button", { name: "No" });
      await waitFor(() => expect(no.disabled).toBe(false), { timeout: 2000 });
      await userEvent.click(no);
      expect(calls.roostAnswer).toHaveBeenCalledWith("q1", false);
      expect(await screen.findByText("That was already answered.")).toBeTruthy();
      expect(screen.queryByText(/^Said no/)).toBeNull();
    });

    it("is off until the person turns it on", async () => {
      calls.roostFeed.mockResolvedValue([]);
      calls.roostTools.mockResolvedValue([{ ...ROOST_TOOLS_ANSWERS[0], answers: false }, ROOST_TOOLS_ANSWERS[1]]);
      render(<RoostView {...handlers()} />);
      await userEvent.click(await screen.findByRole("button", { name: "Connections" }));
      await userEvent.click(screen.getByRole("switch", { name: /allow or deny Claude Code/ }));
      expect(calls.roostSetAnswers).toHaveBeenLastCalledWith("claude-code", true);
      await userEvent.click(screen.getByRole("switch", { name: /allow or deny Codex/ }));
      expect(calls.roostSetAnswers).toHaveBeenLastCalledWith("codex", true);
    });

    it("says above the buttons when a command leaves the locked copy", async () => {
      calls.roostFeed.mockResolvedValue([ROOST_ASK]);
      const { unmount } = render(<RoostView {...handlers()} />);
      await screen.findByRole("button", { name: "Allow once" });
      expect(screen.queryByText(/runs outside/)).toBeNull();
      unmount();
      calls.roostFeed.mockResolvedValue([{ ...ROOST_ASK, ask: { ...ROOST_ASK.ask!, outside: true } }]);
      const claude = render(<RoostView {...handlers()} />);
      await screen.findByText(/runs outside Claude Code's lock/);
      expect(screen.queryByText(/stops and waits/)).toBeNull();
      claude.unmount();
      calls.roostFeed.mockResolvedValue([ROOST_ASK_CODEX]);
      render(<RoostView {...handlers()} />);
      const said = await screen.findByText(/outside the locked copy that Codex works in/);
      const allow = screen.getByRole("button", { name: "Allow once" });
      expect(said.compareDocumentPosition(allow) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });

    it("offers Always allow only for a command that can be remembered, and asks where", async () => {
      calls.roostFeed.mockResolvedValue([ROOST_ASK]);
      const { unmount } = render(<RoostView {...handlers()} />);
      await screen.findByRole("button", { name: "Allow once" });
      // ROOST_ASK's command chains two commands with &&, so it can't be remembered.
      expect(screen.queryByRole("button", { name: "Always allow…" })).toBeNull();
      unmount();

      calls.roostFeed.mockResolvedValue([ROOST_ASK_REMEMBER]);
      render(<RoostView {...handlers()} />);
      const remember = await screen.findByRole<HTMLButtonElement>("button", { name: "Always allow…" });
      await waitFor(() => expect(remember.disabled).toBe(false), { timeout: 2000 });
      await userEvent.click(remember);
      expect(screen.queryByRole("button", { name: "Always allow…" })).toBeNull();
      await userEvent.click(screen.getByRole("button", { name: "This project" }));
      expect(calls.roostRememberAndAnswer).toHaveBeenCalledWith(ROOST_ASK_REMEMBER.ask!.id, "project");
      expect(await screen.findByText(`Always allowed: ${ROOST_ASK_REMEMBER.title}`)).toBeTruthy();
    });
  });
});
