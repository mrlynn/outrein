import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { NewProjectDialog } from "./NewProjectDialog";
import { ShortenNameDialog, isLongName, keepFullName } from "./ShortName";

const LONG = "A browser Breakout game my kids can play on the iPad, with levels";

describe("Short project names", () => {
  it("knows a long name", () => {
    expect(isLongName("Breakout game")).toBe(false);
    expect(isLongName("Native Mac Agent Harness")).toBe(false);
    expect(isLongName("Native Mac App Open Weight Agent Harness")).toBe(true);
  });

  it("keeps the full text in the goal", () => {
    expect(keepFullName(LONG, "")).toBe(LONG);
    expect(keepFullName(LONG, `${LONG}.`)).toBe(`${LONG}.`);
    expect(keepFullName(LONG, "Five levels.")).toBe(`${LONG}\n\nFive levels.`);
  });

  it("offers a short name before creating a project with a long one", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn(async () => {});
    const onSuggestName = vi.fn(async () => ({ name: "Breakout iPad Game", source: "model" as const }));
    render(<NewProjectDialog open onClose={() => {}} onCreate={onCreate} onChooseFolder={async () => null} onSuggestName={onSuggestName} />);
    await user.type(screen.getByRole("textbox", { name: "Name" }), LONG);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(onCreate).not.toHaveBeenCalled();
    const field = (await screen.findByRole("textbox", { name: "Short name" })) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe("Breakout iPad Game"));
    expect(onSuggestName).toHaveBeenCalledWith(LONG, "");
    await user.clear(field);
    await user.type(field, "Kids Breakout");
    await user.click(screen.getByRole("button", { name: "Use Short Name" }));
    expect(onCreate).toHaveBeenCalledWith({
      draft: { name: "Kids Breakout", goal: LONG, instructions: "", workspace: null, model: null, files: [] },
    });
  });

  it("can keep the full name, and falls back when the suggestion fails", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn(async () => {});
    render(
      <NewProjectDialog open onClose={() => {}} onCreate={onCreate} onChooseFolder={async () => null} onSuggestName={async () => Promise.reject(new Error("down"))} />,
    );
    await user.type(screen.getByRole("textbox", { name: "Name" }), LONG);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    const field = (await screen.findByRole("textbox", { name: "Short name" })) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe("A browser Breakout game"));
    await user.click(screen.getByRole("button", { name: "Keep Full Name" }));
    expect(onCreate).toHaveBeenCalledWith({
      draft: { name: LONG, goal: "", instructions: "", workspace: null, model: null, files: [] },
    });
  });

  it("creates short names straight away", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn(async () => {});
    const onSuggestName = vi.fn();
    render(<NewProjectDialog open onClose={() => {}} onCreate={onCreate} onChooseFolder={async () => null} onSuggestName={onSuggestName} />);
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Taxes");
    await user.click(screen.getByRole("button", { name: "Create Project" }));
    expect(onSuggestName).not.toHaveBeenCalled();
    expect(onCreate).toHaveBeenCalled();
  });

  it("shortens an existing project's name", async () => {
    const user = userEvent.setup();
    const onUse = vi.fn(async () => {});
    render(<ShortenNameDialog open name={LONG} onClose={() => {}} onUse={onUse} suggest={async () => ({ name: "Breakout", source: "heuristic" })} />);
    const field = (await screen.findByRole("textbox", { name: "Short name" })) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe("Breakout"));
    expect(screen.getByText(/Shortened from the first words/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Use Short Name" }));
    expect(onUse).toHaveBeenCalledWith("Breakout");
  });
});
