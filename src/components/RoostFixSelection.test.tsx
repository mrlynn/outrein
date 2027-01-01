import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { RoostPlan } from "../api";
import { ROOST_BOARD_BOTH, ROOST_PLAN } from "../ui/roostFixture";

const calls = vi.hoisted(() => ({ plan: vi.fn(), start: vi.fn().mockResolvedValue(undefined) }));
vi.mock("../api", async (original) => {
  const mod = await original<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, roostStartPlan: calls.plan, roostStart: calls.start } };
});
const { RoostStart } = await import("./RoostStart");

it("suggests the builder without selecting it, and discards previews when switching away and back", async () => {
  const user = userEvent.setup();
  const pending: ((plan: RoostPlan) => void)[] = [];
  calls.plan.mockImplementation(() => new Promise<RoostPlan>((resolve) => pending.push(resolve)));
  const card = ROOST_BOARD_BOTH.cards.find((c) => c.id === "roost-3")!;
  render(<RoostStart card={card} job="fix" tools={["claude-code", "codex"]} first="claude-code" suggested={["claude-code"]} onStarted={vi.fn()} onClose={vi.fn()} />);
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByText(/Suggested builder: Claude Code/)).toBeTruthy();
  expect(dialog.getByRole("button", { name: "Start" })).toHaveProperty("disabled", true);
  expect(calls.plan).not.toHaveBeenCalled();
  expect(calls.start).not.toHaveBeenCalled();

  await user.click(dialog.getByRole("button", { name: "Codex" }));
  expect(calls.plan).toHaveBeenLastCalledWith(card.id, "fix", "codex");
  await user.click(dialog.getByRole("button", { name: "Claude Code" }));
  expect(calls.plan).toHaveBeenLastCalledWith(card.id, "fix", "claude-code");
  await user.click(dialog.getByRole("button", { name: "Codex" }));
  expect(calls.plan).toHaveBeenLastCalledWith(card.id, "fix", "codex");
  const fresh: RoostPlan = { ...ROOST_PLAN, tool: "codex", job: "fix", text: "Fresh explicit fix preview" };
  await act(async () => {
    pending[0]({ ...fresh, text: "Obsolete Codex preview" });
    pending[1]({ ...fresh, tool: "claude-code", text: "Obsolete Claude preview" });
  });
  expect(dialog.queryByRole("region", { name: "What it is told" })).toBeNull();
  expect(dialog.getByRole("button", { name: "Start Codex" })).toHaveProperty("disabled", true);
  expect(calls.start).not.toHaveBeenCalled();
  await act(async () => pending[2](fresh));
  expect(dialog.getByRole("region", { name: "What it is told" }).textContent).toBe(fresh.text);
  await user.click(dialog.getByRole("button", { name: "Start Codex" }));
  expect(calls.start).toHaveBeenCalledExactlyOnceWith(fresh);
});
