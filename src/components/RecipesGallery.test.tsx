import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipesGallery } from "./RecipesGallery";
import { SAMPLE_RECIPES, SAMPLE_RUN } from "../recipes/fixture";

describe("RecipesGallery", () => {
  it("shows the starter recipe and starts a preview", async () => {
    const user = userEvent.setup();
    const onPreview = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[SAMPLE_RUN]}
        onRun={() => {}}
        onPreview={onPreview}
        onOpenRuns={() => {}}
      />,
    );
    expect(screen.getByRole("heading", { name: "Recipes" })).toBeTruthy();
    expect(screen.getByText("Poetry Assistant")).toBeTruthy();
    expect(screen.getByText("5 stages")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Preview" }));
    expect(onPreview).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
  });
});
