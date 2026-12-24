import { describe, expect, it } from "vitest";
import { isRecipeSharePath, pathForDroppedRecipe, suggestedRecipeFilename } from "./share";

describe("recipe share names", () => {
  it("uses the recipe name as the default file name", () => {
    expect(suggestedRecipeFilename("Poetry Assistant")).toBe("Poetry Assistant.outrein-recipe");
    expect(suggestedRecipeFilename("  ")).toBe("Recipe.outrein-recipe");
  });

  it("recognizes a share file by extension", () => {
    expect(isRecipeSharePath("/tmp/Garden notes.outrein-recipe")).toBe(true);
    expect(isRecipeSharePath("/tmp/notes.zip")).toBe(false);
  });

  it("ignores a dropped file that is not a recipe", async () => {
    const file = new File(["nope"], "notes.zip");
    expect(await pathForDroppedRecipe(file)).toBeNull();
  });
});
