import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { demoLink } from "./link/demo";
import type { Command, Glance } from "./link/link";
import { LinkContext } from "./link/LinkContext";
import { found, roostLine, RoostScreen } from "./screens/RoostScreen";

const phone = () => {
  const link = demoLink({ paired: true, params: new URLSearchParams() });
  render(<LinkContext.Provider value={link}><App /></LinkContext.Provider>);
  fireEvent.click(screen.getByRole("button", { name: /^Roost/ }));
  return link;
};
const stage = (name: RegExp) => screen.getByRole("button", { name });

afterEach(() => vi.useRealTimers());

/** Roost with one card, about which Claude Code asks this. */
function asked(more: Partial<Command> = {}) {
  const paper = demoLink({ paired: true, params: new URLSearchParams() });
  paper.watch(true);
  const command = vi.fn();
  const heard = new Set<() => void>();
  let now = paper.get();
  const ask = (next: Partial<Command>) => {
    const card = paper.get().roost!.cards.find((c) => c.needs?.command)!;
    const needs = { ...card.needs!, command: { ...card.needs!.command!, ...next } };
    now = { ...now, roost: { ...now.roost!, cards: [{ ...card, needs }] } };
    heard.forEach((f) => f());
  };
  ask(more);
  const link = { ...paper, get: () => now, watch: () => {}, command, subscribe: (f: () => void) => (heard.add(f), () => heard.delete(f)) };
  render(<LinkContext.Provider value={link}><RoostScreen onBack={() => {}} onChat={() => {}} /></LinkContext.Provider>);
  fireEvent.click(screen.getByRole("button", { name: /Print labels/ }));
  return { command, ask };
}
const no = () => screen.getByRole("button", { name: "No" }) as HTMLButtonElement;
const feather = () => screen.queryByRole("button", { name: /^Allow once/ });

test("Roost opens where an assistant stands still, and shows its whole command", () => {
  phone();
  expect(stage(/^Working/).getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: /Print labels/ }));
  expect(screen.getByRole("group", { name: "The command" }).textContent).toContain("npm test -- labels\nnpm run build");
  expect(screen.queryByRole("button", { name: /always|start/i })).toBeNull();
});

test("an idea goes to Ready, and Roost is let go of when it is left", () => {
  const link = phone();
  fireEvent.click(stage(/^Ideas/));
  fireEvent.click(screen.getByRole("button", { name: /Share a garden/ }));
  fireEvent.click(screen.getByRole("button", { name: "Move to Ready" }));
  // The sheet is still on its way out.
  expect(screen.getByRole("button", { name: /^Ready/, hidden: true }).textContent).toContain("2");
  fireEvent.click(screen.getByRole("button", { name: "Back", hidden: true }));
  expect(link.get().roost).toBeNull();
});

test("a card is found by its title, its number or its pull request", () => {
  const link = demoLink({ paired: true, params: new URLSearchParams() });
  act(() => link.watch(true));
  const ids = (q: string) => found(link.get().roost!.cards, q).map((c) => c.id);
  expect(ids("labels bed")).toEqual(["garden#28"]);
  expect(ids("#40")).toEqual(["garden#31"]);
  expect(ids("roost-7")).toEqual(["roost-7"]);
  expect(ids("nothing")).toEqual([]);
});

test("the first screen says who needs you before anything else", () => {
  const line = (over: Partial<Glance>) => roostLine({ waiting: [], working: [], pulls: 0, ...over });
  expect(line({ waiting: ["Codex"], pulls: 2 })).toBe("Codex needs you");
  expect(line({ waiting: ["Codex", "Codex"] })).toBe("Two sessions need you");
  expect(line({ pulls: 1, working: ["Codex"] })).toBe("One pull request needs you");
  expect(line({ working: ["Claude Code", "Codex"] })).toBe("Two sessions at work");
  expect(line({})).toBe("No other assistant needs you");
});

test("a no is one tap, but not in the first second", () => {
  vi.useFakeTimers();
  const { command } = asked();
  fireEvent.click(no());
  expect(command).not.toHaveBeenCalled();
  act(() => void vi.advanceTimersByTime(1000));
  fireEvent.click(no());
  expect(command.mock.calls).toEqual([["labels", false]]);
});

test("a yes takes the feather and the person, for the question on screen", async () => {
  vi.useFakeTimers();
  const { command, ask } = asked();
  fireEvent.click(feather()!, { detail: 0 });
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(command.mock.calls).toEqual([["labels", true]]);
  // Another question in its place starts anew.
  act(() => void vi.advanceTimersByTime(2000));
  act(() => ask({ ask: "next", text: "git push" }));
  expect(no().disabled).toBe(true);
  expect(feather()!.textContent).toBe("Hold the feather to allow once");
});

test("a long command can be allowed only once all of it is shown", () => {
  asked({ text: Array.from({ length: 20 }, (_, i) => `echo ${i}`).join("\n") });
  expect(feather()).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show all" }));
  expect(feather()).toBeTruthy();
});

test("without the switch on the Mac there is nothing to press", () => {
  asked({ ask: null });
  expect(screen.getByText(/Answer this on Mac mini.*under Connections/)).toBeTruthy();
  expect(feather()).toBeNull();
  expect(screen.queryByRole("button", { name: "No" })).toBeNull();
});
