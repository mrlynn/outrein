import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ASLEEP, DROWSY, NIGHT, NIGHT_MAP, NIGHTS, SLEEP_SETTINGS } from "../sleep/fixture";
import type { ModelEntry } from "../api";

afterEach(() => cleanup());

const sleepNights = vi.fn(() => Promise.resolve(NIGHTS));
const sleepNight = vi.fn((id: string) => Promise.resolve(id === "n1" ? NIGHT : { ...NIGHT, night: NIGHTS[1], proposals: [], writes: [] }));
const sleepDecide = vi.fn((_id: string, action: string) => Promise.resolve(action === "keep" ? "kept" : action === "edit" ? "edited" : action === "reject" ? "rejected" : "wrong"));
const sleepUndo = vi.fn(() => Promise.resolve({ restored: ["pages/components/levels.md"], skipped: ["pages/decisions/difficulty.md"] }));
const sleepFileHeld = vi.fn(() => Promise.resolve({ created: 2, updated: 0, facts: 2 }));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      sleepNights: () => sleepNights(),
      sleepNight: (id: string) => sleepNight(id),
      sleepNightMap: (id: string) => (id === "n1" ? Promise.resolve(NIGHT_MAP) : Promise.reject(new Error("no map"))),
      sleepDecide: (id: string, action: string) => sleepDecide(id, action),
      sleepUndo: () => sleepUndo(),
      sleepFileHeld: () => sleepFileHeld(),
    },
  };
});

const { SleepScreen, elapsed, placeProjects, stageLine } = await import("./SleepScreen");
const { DreamJournal } = await import("./DreamJournal");
const { GoToSleepDialog } = await import("./GoToSleepDialog");

describe("sleep screen", () => {
  it("says what the night is doing", () => {
    expect(stageLine(ASLEEP)).toBe("Sorting the day · 9 of 25");
    expect(stageLine(DROWSY)).toBe("Waiting for 1 running chat to finish");
    expect(stageLine({ ...ASLEEP, state: "waking" })).toBe("Finishing up and saving what it has");
    expect(stageLine({ ...ASLEEP, stage: "verify", n: null, of: null })).toBe("Checking what it learned");
    expect(elapsed(40_000)).toBe("40 s");
    expect(elapsed(12 * 60_000)).toBe("12 min");
    expect(elapsed(64 * 60_000)).toBe("1 h 04 min");
  });

  it("places every project star inside the sky", () => {
    const placed = placeProjects(Array.from({ length: 12 }, (_, i) => ({ id: `p${i}`, name: `P${i}`, chats: i + 1 })));
    expect(placed).toHaveLength(9);
    for (const q of placed) {
      expect(q.x).toBeGreaterThan(0);
      expect(q.x).toBeLessThan(1);
      expect(q.y).toBeGreaterThan(0);
      expect(q.y).toBeLessThan(0.8);
    }
  });

  it("wakes on the button and on Esc", async () => {
    const onWake = vi.fn();
    render(<SleepScreen status={ASLEEP} onWake={onWake} now={Date.parse("2026-12-14T02:07:10Z")} still />);
    expect(screen.getByText("Asleep")).toBeTruthy();
    expect(screen.getByText("dreaming about Breakout levels refactor")).toBeTruthy();
    expect(screen.getByText(/Asleep for 7 min/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Wake Up" }));
    await userEvent.keyboard("{Escape}");
    expect(onWake).toHaveBeenCalledTimes(2);
  });

  it("tracks dusk, sleep and both ways of waking without requiring motion", () => {
    const scene = (status: typeof ASLEEP) => <SleepScreen status={status} onWake={() => {}} still />;
    const { container, rerender } = render(scene(DROWSY));
    expect(container.querySelector('[data-time="dusk"]')).toBeTruthy();
    rerender(scene(ASLEEP));
    expect(container.querySelector('[data-time="night"]')).toBeTruthy();
    expect(container.querySelector(".engraved-dreaming[data-still]")).toBeTruthy();
    for (const status of [{ ...ASLEEP, stage: "wake" }, { ...ASLEEP, state: "waking" as const }]) {
      rerender(scene(status));
      expect(container.querySelector('[data-time="dawn"]')).toBeTruthy();
      expect(container.querySelector(".engraved-waking[data-still]")).toBeTruthy();
    }
  });

  it("offers to stay awake while drowsy", () => {
    render(<SleepScreen status={DROWSY} onWake={() => {}} still />);
    expect(screen.getByRole("button", { name: "Stay Awake" })).toBeTruthy();
  });
});

describe("dream journal", () => {
  it("keeps, edits and rejects memory changes", async () => {
    const onChanged = vi.fn();
    render(<DreamJournal onOpenChat={() => {}} onSleep={() => {}} onChanged={onChanged} />);
    const review = await screen.findByRole("region", { name: "Morning review" });
    expect(within(review).getByText(/3 changes to your memories/)).toBeTruthy();
    const editor = within(review).getByRole("article", { name: "Update a memory" });
    await userEvent.click(within(editor).getByRole("button", { name: "Keep" }));
    await waitFor(() => expect(within(editor).getByText("Kept")).toBeTruthy());
    expect(sleepDecide).toHaveBeenCalledWith("p1", "keep");
    expect(onChanged).toHaveBeenCalled();

    const merge = within(review).getByRole("article", { name: "Merge memories" });
    await userEvent.click(within(merge).getByRole("button", { name: "No" }));
    await waitFor(() => expect(within(merge).getByText("Not kept")).toBeTruthy());
  });

  it("opens the source chat at its message", async () => {
    const onOpenChat = vi.fn();
    render(<DreamJournal onOpenChat={onOpenChat} onSleep={() => {}} />);
    await userEvent.click(await screen.findByText("Set up Zed for Rust · 2026-12-13"));
    expect(onOpenChat).toHaveBeenCalledWith("c7", "msg-71");
  });

  it("undoes a project's pages and files held facts", async () => {
    render(<DreamJournal onOpenChat={() => {}} onSleep={() => {}} />);
    const learned = await screen.findByRole("region", { name: "What it learned" });
    await userEvent.click(within(learned).getByRole("button", { name: "Undo This Night" }));
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("Put back 1 page. Left 1 you changed since."));
    await userEvent.click(within(learned).getByRole("button", { name: "Turn On the Wiki and File 2 Facts" }));
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("Turned on the wiki and filed 2 facts."));
    expect(sleepFileHeld).toHaveBeenCalled();
  });

  it("draws what it dreamt, and a thread leads back to its chat", async () => {
    const onOpenChat = vi.fn();
    render(<DreamJournal onOpenChat={onOpenChat} onSleep={() => {}} stillMap />);
    const dreamt = await screen.findByRole("region", { name: "Dream Observatory" });
    const chart = within(dreamt).getByRole("img");
    expect(chart.getAttribute("aria-label")).toMatch(/5 bridges between projects and preferences/);
    const fact = within(dreamt).getByRole("button", { name: /^Learned tonight: Levels live in src\/levels.json/ });
    await userEvent.hover(fact);
    expect(within(dreamt).getByTestId("map-caption").textContent).toMatch(/Echoes 2 things in Garden planner/);
    await userEvent.click(fact);
    expect(onOpenChat).not.toHaveBeenCalled();
    expect(fact.getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(within(dreamt).getByRole("button", { name: "Open source chat" }));
    expect(onOpenChat).toHaveBeenCalledWith("c1");
  });

  it("leaves the chart out when a night has no map", async () => {
    render(<DreamJournal onOpenChat={() => {}} onSleep={() => {}} initialNight="n0" />);
    await screen.findByText("Woken early");
    expect(screen.queryByRole("region", { name: "Dream Observatory" })).toBeNull();
  });

  it("invites a first night when there are none", async () => {
    const onSleep = vi.fn();
    render(<DreamJournal onOpenChat={() => {}} onSleep={onSleep} fixture={{ nights: [], details: {} }} />);
    await userEvent.click(screen.getByRole("button", { name: "Go to Sleep…" }));
    expect(onSleep).toHaveBeenCalled();
  });
});

describe("go to sleep", () => {
  const models = [
    { key: "ollama::qwen4:latest", name: "qwen4:latest" },
    { key: "ollama::qwen3:8b", name: "qwen3:8b" },
  ] as ModelEntry[];

  it("starts with the chosen length and saves it as the default", async () => {
    const onSleep = vi.fn(() => Promise.resolve());
    render(<GoToSleepDialog open models={models} settings={SLEEP_SETTINGS} running={2} firstNight onClose={() => {}} onSleep={onSleep} />);
    expect(screen.getByText(/from the last 7 days/)).toBeTruthy();
    await userEvent.click(screen.getByLabelText("2 hours"));
    await userEvent.click(screen.getByLabelText("Don't wait for the 2 running chats"));
    await userEvent.click(screen.getByRole("button", { name: "Go to Sleep" }));
    expect(onSleep).toHaveBeenCalledWith(
      { model: "ollama::qwen4:latest", maxMinutes: 120, force: true, allowBattery: false, trigger: "manual" },
      { ...SLEEP_SETTINGS, model: "ollama::qwen4:latest", maxMinutes: 120 },
    );
  });

  it("shows why it couldn't sleep", async () => {
    const onSleep = vi.fn(() => Promise.reject("This Mac is on battery, so Outrein won't sleep."));
    render(<GoToSleepDialog open models={models} settings={SLEEP_SETTINGS} running={0} firstNight={false} onClose={() => {}} onSleep={onSleep} />);
    expect(screen.queryByText(/running chat/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Go to Sleep" }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/on battery/);
  });
});
