import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { App } from "./App";
import { demoLink } from "./link/demo";
import type { Snapshot } from "./link/link";
import { LinkContext } from "./link/LinkContext";

/** The first screen, with the list of who can answer opened. */
function pick(over: Partial<Snapshot>) {
  const paper = demoLink({ paired: true, params: new URLSearchParams() });
  const now = { ...paper.get(), ...over };
  render(<LinkContext.Provider value={{ ...paper, get: () => now }}><App /></LinkContext.Provider>);
  fireEvent.click(screen.getByRole("button", { name: "Pip answers. Change" }));
}
const away = { name: "Studio", awake: false };

test("without a list it says why nobody can be picked", () => {
  pick({ mac: away, choices: null });
  expect(screen.getByText(/this phone can’t reach it right now/)).toBeTruthy();
  expect(screen.queryByRole("radio")).toBeNull();
});

test("while the Mac is away, the list it last had can be picked from", () => {
  pick({ mac: away });
  expect(screen.getAllByRole("radio").length).toBeGreaterThan(2);
  expect(screen.getByText(/Studio isn’t answering/)).toBeTruthy();
});
