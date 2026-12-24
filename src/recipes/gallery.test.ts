import { describe, expect, it } from "vitest";
import { alreadyAdded, galleryMatches, type GalleryEntry } from "./gallery";

const entry: GalleryEntry = {
  id: "gallery.weekly-review",
  name: "Weekly review",
  icon: "notes",
  promise: "Close the week, name what moved, and pick a few things for next week.",
  duration: "A short sitting",
  stageCount: 4,
  tools: [],
  privacy: "Stays on this Mac. No web. No shell. Sleep stays out. Global memory stays out.",
  author: "mrlynn",
  version: "1.0.0",
  sha256: "abc",
  updated: "2026-12-24",
  file: "weekly-review.outrein-recipe",
};

describe("shared gallery helpers", () => {
  it("marks a recipe as already added when its id is here", () => {
    expect(alreadyAdded(entry, ["gallery.weekly-review"])).toBe(true);
    expect(alreadyAdded(entry, ["builtin.poetry-assistant"])).toBe(false);
  });

  it("filters cards by name, promise, or author", () => {
    expect(galleryMatches(entry, "weekly")).toBe(true);
    expect(galleryMatches(entry, "mrlynn")).toBe(true);
    expect(galleryMatches(entry, "poetry")).toBe(false);
  });
});
