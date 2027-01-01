import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ROOST_BOARD_BOTH, ROOST_NOW } from "../ui/roostFixture";
import { RoostBoard } from "./RoostBoard";

const show = () => render(<RoostBoard fixture={ROOST_BOARD_BOTH} at={ROOST_NOW} active views={null} problem={null} note="" busy={null} onOpen={vi.fn()} onAnswer={vi.fn()} onConnections={vi.fn()} />);

it("shows task context and the assigned crew before a card is ready", () => {
  show();
  const card = within(screen.getByRole("listitem", { name: "Share a garden plan by link" }));
  expect(card.getByText(/It has to print on one sheet/)).toBeTruthy();
  expect(card.getByText(/Codex builds/)).toBeTruthy();
  expect(card.getByText("Ideas")).toBeTruthy();
});

it("keeps the board mounted and restores keyboard focus when task details close", async () => {
  const user = userEvent.setup();
  show();
  const boardColumn = screen.getByRole("region", { name: "Ideas" });
  const title = screen.getByRole("button", { name: "Share a garden plan by link" });
  await user.click(title);
  const panel = screen.getByRole("dialog", { name: "Task details" });
  expect(boardColumn.isConnected).toBe(true);
  expect(within(panel).getByRole("region", { name: "Who works on it" })).toBeTruthy();
  expect(within(panel).getByRole("button", { name: "Start Codex" })).toBeTruthy();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Task details" })).toBeNull());
  expect(screen.getByRole("region", { name: "Ideas" })).toBe(boardColumn);
  expect(document.activeElement).toBe(title);
});

it("updates the card's assignment from the panel without starting work", async () => {
  const user = userEvent.setup();
  show();
  await user.click(screen.getByRole("button", { name: "Share a garden plan by link" }));
  await user.click(screen.getByRole("button", { name: "Who builds it: Codex" }));
  await user.click(screen.getByRole("menuitemcheckbox", { name: "Claude Code" }));
  await user.keyboard("{Escape}");
  expect(screen.getByRole("dialog", { name: "Task details" })).toBeTruthy();
  expect(screen.queryByRole("dialog", { name: /^Start / })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Back to the board" }));
  const card = within(await screen.findByRole("listitem", { name: "Share a garden plan by link" }));
  expect(card.getByText(/Claude Code and Codex build/)).toBeTruthy();
});
