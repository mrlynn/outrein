import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipesGallery } from "./RecipesGallery";
import { SAMPLE_BROKEN, SAMPLE_GALLERY_RECIPES, SAMPLE_RECIPES, SAMPLE_RESUME_RUN } from "../recipes/fixture";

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
    expect(screen.getAllByText("About an hour").length).toBeGreaterThan(0);
    expect(screen.getByLabelText("Poetry Assistant stages")).toBeTruthy();
    expect(screen.getAllByText("Built in").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Poetry Assistant. A personal poem, shaped with you." }));
    expect(onOpen).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(onResume).toHaveBeenCalledWith(SAMPLE_RESUME_RUN);
  });

  it("marks a broken user recipe and offers Duplicate", async () => {
    const user = userEvent.setup();
    const onDuplicate = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_GALLERY_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        onDuplicate={onDuplicate}
      />,
    );
    expect(screen.getAllByText(SAMPLE_BROKEN.problem ?? "").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Yours").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Actions for Poetry Assistant" }));
    await user.click(screen.getByRole("menuitem", { name: "Duplicate" }));
    expect(onDuplicate).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
  });

  it("offers New recipe, and Edit on a copy you own", async () => {
    const user = userEvent.setup();
    const onNew = vi.fn();
    const onEdit = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_GALLERY_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        onNew={onNew}
        onEdit={onEdit}
      />,
    );
    await user.click(screen.getByRole("button", { name: "New recipe" }));
    expect(onNew).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Actions for Poetry Assistant" }));
    expect(screen.queryByRole("menuitem", { name: "Edit" })).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Actions for Meeting notes to action items copy" }));
    await user.click(screen.getByRole("menuitem", { name: "Edit" }));
    expect(onEdit).toHaveBeenCalled();
  });

  it("offers Export recipe on a card, including a built-in", async () => {
    const user = userEvent.setup();
    const onExport = vi.fn();
    const onImport = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_GALLERY_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        onExport={onExport}
        onImport={onImport}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Import recipe…" }));
    expect(onImport).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Actions for Poetry Assistant" }));
    await user.click(screen.getByRole("menuitem", { name: "Export recipe…" }));
    expect(onExport).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
  });

  it("offers Share to gallery on a recipe you own", async () => {
    const user = userEvent.setup();
    const onShare = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_GALLERY_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        onShare={onShare}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Actions for Poetry Assistant" }));
    expect(screen.queryByRole("menuitem", { name: "Share to gallery…" })).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Actions for Meeting notes to action items copy" }));
    await user.click(screen.getByRole("menuitem", { name: "Share to gallery…" }));
    expect(onShare).toHaveBeenCalled();
  });

  it("shows the lock only on built-in recipes", () => {
    render(
      <RecipesGallery
        recipes={SAMPLE_GALLERY_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
      />,
    );
    expect(screen.getAllByTitle("Stays on this Mac").length).toBe(SAMPLE_RECIPES.length);
  });

  it("deletes an in-progress run from its menu", async () => {
    const user = userEvent.setup();
    const onDeleteRun = vi.fn();
    render(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[SAMPLE_RESUME_RUN]}
        onOpen={() => {}}
        onResume={() => {}}
        onDeleteRun={onDeleteRun}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Actions for Poem for a friend" }));
    await user.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(onDeleteRun).toHaveBeenCalledWith(SAMPLE_RESUME_RUN);
  });

  it("hides a built-in recipe and offers Show hidden", async () => {
    const user = userEvent.setup();
    const onHide = vi.fn();
    const { rerender } = render(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        onHide={onHide}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Actions for Poetry Assistant" }));
    await user.click(screen.getByRole("menuitem", { name: "Hide" }));
    expect(onHide).toHaveBeenCalledWith(SAMPLE_RECIPES[0]);
    rerender(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[]}
        hiddenIds={[SAMPLE_RECIPES[0].id]}
        onOpen={() => {}}
        onResume={() => {}}
        onHide={onHide}
        onUnhide={() => {}}
      />,
    );
    expect(screen.queryByRole("button", { name: "Poetry Assistant. A personal poem, shaped with you." })).toBeNull();
    expect(screen.getByRole("button", { name: "Show hidden (1)" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Show hidden (1)" }));
    expect(screen.getByRole("button", { name: "Poetry Assistant. A personal poem, shaped with you." })).toBeTruthy();
  });

  it("opens Shared without fetching until that tab is chosen", async () => {
    const user = userEvent.setup();
    const fetch = vi.fn().mockResolvedValue({
      fromCache: false,
      offline: false,
      index: { version: 1, updated: "2026-12-24", recipes: [] },
    });
    render(
      <RecipesGallery
        recipes={SAMPLE_RECIPES}
        runs={[]}
        onOpen={() => {}}
        onResume={() => {}}
        galleryApi={{ fetch, download: async () => "/tmp/x.outrein-recipe" }}
      />,
    );
    expect(fetch).not.toHaveBeenCalled();
    await user.click(screen.getByRole("tab", { name: "Shared" }));
    expect(fetch).toHaveBeenCalledTimes(1);
  });
});
