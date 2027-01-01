import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ROOST_BOARD_BOTH, ROOST_NOW } from "../ui/roostFixture";
import { RoostBoard } from "./RoostBoard";

const show = (fixture = ROOST_BOARD_BOTH) => render(<RoostBoard fixture={fixture} at={ROOST_NOW} active views={null} problem={null} note="" busy={null} onOpen={vi.fn()} onAnswer={vi.fn()} onConnections={vi.fn()} />);
const title = "Share a garden plan by link";

it("announces task details as a named modal dialog", async () => {
  const user = userEvent.setup();
  show();
  await user.click(screen.getByRole("button", { name: title }));
  expect(screen.getByRole("dialog", { name: "Task details" }).getAttribute("aria-modal")).toBe("true");
});

it("returns focus to the current title after moving the open task to another column", async () => {
  const user = userEvent.setup();
  show();
  const original = screen.getByRole("button", { name: title });
  await user.click(original);
  await user.click(screen.getByRole("button", { name: "Move to Ready" }));
  expect(original.isConnected).toBe(false);
  await user.keyboard("{Escape}");
  const moved = await within(screen.getByRole("region", { name: "Ready" })).findByRole("button", { name: title });
  await waitFor(() => expect(document.activeElement).toBe(moved));
});

it("returns focus to the board when a moved task is beyond the column's visible cards", async () => {
  const user = userEvent.setup();
  const task = ROOST_BOARD_BOTH.cards.find((c) => c.title === title)!;
  const ahead = Array.from({ length: 8 }, (_, i) => ({ ...task, id: `fixture-${i}`, title: `Ready task ${i}`, column: "ready" as const }));
  show({ ...ROOST_BOARD_BOTH, cards: [...ahead, task] });
  await user.click(screen.getByRole("button", { name: title }));
  await user.click(screen.getByRole("button", { name: "Move to Ready" }));
  await user.click(screen.getByRole("button", { name: "Back to the board" }));
  await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 })));
  expect(screen.queryByRole("button", { name: title })).toBeNull();
  expect(screen.getByRole("button", { name: "Show all 9" })).toBeTruthy();
});
