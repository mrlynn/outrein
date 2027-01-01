import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { PreviewApp } from "./preview";
import { ROOST_ASK, ROOST_ASK_CODEX, ROOST_BOARD_ASKS, ROOST_TOOLS_ANSWERS } from "./ui/roostFixture";

const view = vi.hoisted(() => vi.fn(() => null));
vi.mock("./components/RoostView", () => ({ RoostView: view }));
afterEach(() => {
  cleanup();
  view.mockClear();
  window.history.replaceState(null, "", "/");
});

it("keeps both Claude and Codex command requests in the answer preview", () => {
  window.history.replaceState(null, "", "/?preview=1#roost-answer");
  render(<PreviewApp />);
  expect(view).toHaveBeenCalledWith(expect.objectContaining({
    fixture: expect.arrayContaining([ROOST_ASK, ROOST_ASK_CODEX]),
    tools: ROOST_TOOLS_ANSWERS,
  }), undefined);
});

it.each(["roost-asks", "roost-asks-card"])("keeps the cloud question board in %s", (route) => {
  window.history.replaceState(null, "", `/?preview=1#${route}`);
  render(<PreviewApp />);
  expect(view).toHaveBeenCalledWith(expect.objectContaining({
    board: ROOST_BOARD_ASKS,
    tools: [],
    openCard: route === "roost-asks-card" ? "you/seeds#36" : undefined,
  }), undefined);
});
