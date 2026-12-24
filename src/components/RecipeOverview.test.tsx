import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeOverview } from "./RecipeOverview";
import { SAMPLE_RECIPES } from "../recipes/fixture";

describe("RecipeOverview", () => {
  it("shows the outcome, stages, privacy, and starters", () => {
    render(<RecipeOverview recipe={SAMPLE_RECIPES[0]} onBack={() => {}} onBegin={() => {}} />);
    expect(screen.getByRole("heading", { name: "Poetry Assistant" })).toBeTruthy();
    expect(screen.getByText("A finished poem you can send in Messages or print as a small card.")).toBeTruthy();
    expect(screen.getByText("Intent")).toBeTruthy();
    expect(screen.getByText("Name who the poem is for and what it should leave them with.")).toBeTruthy();
    expect(screen.getByText(/leaves Sleep and global memory out/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Start from an idea/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Bring a poem I wrote/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Pick a form first/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Begin" })).toBeTruthy();
    expect(screen.getByText("Built in")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Delete" })).toBeNull();
  });

  it("offers Duplicate, and Delete only for a user copy", () => {
    const onDuplicate = vi.fn();
    const onDelete = vi.fn();
    render(
      <RecipeOverview
        recipe={{ ...SAMPLE_RECIPES[0], id: "user.poetry-copy", name: "Poetry Assistant copy", source: "user", starter: false }}
        onBack={() => {}}
        onBegin={() => {}}
        onDuplicate={onDuplicate}
        onDelete={onDelete}
      />,
    );
    expect(screen.getByText("Yours")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Duplicate" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Delete" })).toBeTruthy();
  });

  it("offers Edit on a recipe you own", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    render(
      <RecipeOverview
        recipe={{ ...SAMPLE_RECIPES[0], id: "user.poetry-copy", name: "Poetry Assistant copy", source: "user", starter: false }}
        onBack={() => {}}
        onBegin={() => {}}
        onEdit={onEdit}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Edit" }));
    expect(onEdit).toHaveBeenCalledTimes(1);
  });

  it("composes the first message from the starter form", async () => {
    const user = userEvent.setup();
    const onBegin = vi.fn();
    render(<RecipeOverview recipe={SAMPLE_RECIPES[0]} initialStarterId="idea" onBack={() => {}} onBegin={onBegin} />);
    await user.type(screen.getByLabelText("Who is it for?"), "a friend");
    await user.click(screen.getByRole("button", { name: "Warm" }));
    await user.click(screen.getByRole("button", { name: "Begin" }));
    expect(onBegin).toHaveBeenCalledTimes(1);
    const payload = onBegin.mock.calls[0][0];
    expect(payload.title).toBe("Poem for a friend");
    expect(payload.message).toContain("Who is it for?: a friend");
    expect(payload.message).toContain("Tone: Warm");
    expect(payload.params.entry_mode).toBe("new_idea");
  });
});
