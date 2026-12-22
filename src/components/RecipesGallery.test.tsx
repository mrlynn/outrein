import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipesGallery } from "./RecipesGallery";
import { SAMPLE_RECIPES, SAMPLE_RESUME_RUN } from "../recipes/fixture";

describe("RecipesGallery", () => {
  it("shows recipe cards and in-progress runs, and opens a recipe", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    const onResume = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[SAMPLE_RESUME_RUN]}
        onOpen={onOpen}
        onResume={onResume}
      />,
    );
    expect(screen.getByRole("heading", { name: "Recipes" })).toBeTruthy();
    expect(screen.getByText("In progress")).toBeTruthy();
    expect(screen.getByText("Poem for a friend")).toBeTruthy();
    expect(screen.getByText("A personal poem, shaped with you.")).toBeTruthy();
    expect(screen.getByText("About an hour")).toBeTruthy();
    expect(screen.getByLabelText("Poetry Assistant stages")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Poetry Assistant/ }));
    expect(onOpen).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(onResume).toHaveBeenCalledWith(SAMPLE_RESUME_RUN);
  });
});
