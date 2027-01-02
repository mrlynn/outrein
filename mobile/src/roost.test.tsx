import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { App } from "./App";
import { demoLink } from "./link/demo";
import type { Glance } from "./link/link";
import { LinkContext } from "./link/LinkContext";
import { found, roostLine } from "./screens/RoostScreen";

const phone = () => {
  const link = demoLink({ paired: true, params: new URLSearchParams() });
  render(<LinkContext.Provider value={link}><App /></LinkContext.Provider>);
  fireEvent.click(screen.getByRole("button", { name: /^Roost/ }));
  return link;
};
const stage = (name: RegExp) => screen.getByRole("button", { name });

test("Roost opens where an assistant stands still, and shows its whole command but no way to allow it", () => {
  phone();
  expect(stage(/^Working/).getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: /Print labels/ }));
  expect(screen.getByRole("group", { name: "The command" }).textContent).toContain("npm test -- labels\nnpm run build");
  expect(screen.getByText(/Answer this on Mac mini/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: /allow|feather|deny|start/i })).toBeNull();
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
