import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeShareSheet } from "./RecipeShareSheet";
import { GALLERY_PR_URL } from "../recipes/gallery";

describe("RecipeShareSheet", () => {
  it("explains the pull request path and can reveal the file", async () => {
    const user = userEvent.setup();
    const onReveal = vi.fn();
    const onOpenGithub = vi.fn();
    render(
      <RecipeShareSheet
        open
        recipeName="Garden notes"
        path="/tmp/Garden notes.outrein-recipe"
        onClose={() => {}}
        onReveal={onReveal}
        onOpenGithub={onOpenGithub}
      />,
    );
    expect(screen.getByRole("heading", { name: "Share to gallery" })).toBeTruthy();
    expect(screen.getByText(/does not upload recipes/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Reveal in Finder" }));
    expect(onReveal).toHaveBeenCalledWith("/tmp/Garden notes.outrein-recipe");
    await user.click(screen.getByRole("button", { name: "Open a pull request" }));
    expect(onOpenGithub).toHaveBeenCalledWith(GALLERY_PR_URL);
  });
});
