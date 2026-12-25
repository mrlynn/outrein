import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeShared } from "./RecipeShared";
import type { GalleryFetch } from "../recipes/gallery";

const fixture: GalleryFetch = {
  fromCache: false,
  offline: false,
  index: {
    version: 1,
    updated: "2026-12-24",
    recipes: [
      {
        id: "gallery.weekly-review",
        name: "Weekly review",
        icon: "notes",
        promise: "Close the week, name what moved, and pick a few things for next week.",
        duration: "A short sitting",
        stageCount: 4,
        tools: ["load_skill"],
        privacy: "Stays on this Mac. No web. No shell. Sleep stays out. Global memory stays out.",
        author: "mrlynn",
        version: "1.0.0",
        sha256: "abc",
        updated: "2026-12-24",
        file: "weekly-review.outrein-recipe",
      },
    ],
  },
};

describe("RecipeShared", () => {
  it("shows shared cards, search, and Already added", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    render(<RecipeShared ownedIds={["gallery.weekly-review"]} fixture={fixture} onOpen={onOpen} />);
    expect(screen.getByText(/fetched from GitHub/)).toBeTruthy();
    expect(screen.getByText("Weekly review")).toBeTruthy();
    expect(screen.getByText("Already added")).toBeTruthy();
    await user.type(screen.getByLabelText("Search shared recipes"), "poetry");
    expect(screen.getByText("No shared recipe matches")).toBeTruthy();
    expect(screen.getByText("Try another word, or clear the search.")).toBeTruthy();
  });

  it("focuses search with Meta+F", async () => {
    const user = userEvent.setup();
    render(<RecipeShared ownedIds={[]} fixture={fixture} onOpen={() => {}} />);
    await user.keyboard("{Meta>}f{/Meta}");
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Search shared recipes" }));
  });

  it("fetches only when asked, and shows an offline note from cache", async () => {
    const fetch = vi.fn().mockResolvedValue({
      ...fixture,
      fromCache: true,
      offline: true,
      note: "The shared gallery could not be reached. Showing the last copy saved on this Mac.",
    });
    render(
      <RecipeShared
        ownedIds={[]}
        api={{ fetch, download: async () => "/tmp/weekly-review.outrein-recipe" }}
        onOpen={() => {}}
      />,
    );
    expect(await screen.findByText("Weekly review")).toBeTruthy();
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/could not be reached/)).toBeTruthy();
    expect(screen.getByText("Shared · mrlynn")).toBeTruthy();
  });
});
