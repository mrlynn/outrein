import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeImportSheet } from "./RecipeImportSheet";
import { SAMPLE_MEETING, SAMPLE_RECIPES } from "../recipes/fixture";
import type { RecipeSharePreview } from "../recipes/share";

const preview: RecipeSharePreview = {
  recipe: {
    ...SAMPLE_MEETING,
    aiTools: ["load_skill", "save_stage_result"],
    deterministicTools: [],
  },
  collision: null,
  formatVersion: 1,
  appVersion: "0.6.0",
  createdAt: "2026-12-24T00:00:00Z",
};

describe("RecipeImportSheet", () => {
  it("shows the recipe preview before adding it", () => {
    render(<RecipeImportSheet open previewData={preview} onClose={() => {}} />);
    expect(screen.getByRole("heading", { name: "Import recipe" })).toBeTruthy();
    expect(screen.getByText("Meeting notes to action items")).toBeTruthy();
    expect(screen.getByText("Turn a messy meeting into decisions and next steps.")).toBeTruthy();
    expect(screen.getByText("Stages")).toBeTruthy();
    expect(screen.getByText(/Gather/)).toBeTruthy();
    expect(screen.getByText("Tools")).toBeTruthy();
    expect(screen.getByText("Load a stage's instructions, Save this stage's result")).toBeTruthy();
    expect(screen.getByText("Privacy")).toBeTruthy();
    expect(screen.getByText("Stays on this Mac. No web. No shell. Sleep stays out. Global memory stays out.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add to my recipes" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("offers Replace or Keep both when the id is already here", async () => {
    const user = userEvent.setup();
    const install = vi.fn().mockResolvedValue({ id: "user.meeting-2", name: SAMPLE_MEETING.name });
    const onImported = vi.fn();
    render(
      <RecipeImportSheet
        open
        path="meeting.outrein-recipe"
        previewData={{
          ...preview,
          collision: {
            existingId: SAMPLE_MEETING.id,
            existingName: SAMPLE_MEETING.name,
            existingSource: "user",
            canReplace: true,
          },
        }}
        api={{
          preview: async () => preview,
          install,
          pickFile: async () => null,
        }}
        onClose={() => {}}
        onImported={onImported}
      />,
    );
    expect(screen.getByText("Meeting notes to action items is already here.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Replace" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Keep both" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add to my recipes" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Keep both" }));
    expect(install).toHaveBeenCalledWith("meeting.outrein-recipe", "keepBoth");
    expect(onImported).toHaveBeenCalled();
  });

  it("does not offer Replace for a built-in id", () => {
    render(
      <RecipeImportSheet
        open
        previewData={{
          recipe: SAMPLE_RECIPES[0],
          collision: {
            existingId: SAMPLE_RECIPES[0].id,
            existingName: SAMPLE_RECIPES[0].name,
            existingSource: "builtin",
            canReplace: false,
          },
          formatVersion: 1,
          appVersion: "0.6.0",
          createdAt: "2026-12-24T00:00:00Z",
        }}
        onClose={() => {}}
      />,
    );
    expect(screen.getByText(/Built-in recipes stay as they are/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Replace" })).toBeNull();
    expect(screen.getByRole("button", { name: "Keep both" })).toBeTruthy();
  });
});
