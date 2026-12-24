import { describe, expect, it } from "vitest";
import {
  addStage,
  blankDocument,
  documentToPreview,
  moveStage,
  previewValidate,
  removeStage,
} from "./document";

describe("recipe document", () => {
  it("moves a stage and rewires what each later stage waits on", () => {
    const start = blankDocument();
    const withTwo = addStage(start.stages);
    expect(withTwo.map((s) => s.label)).toEqual(["Start", "Stage 2"]);
    const moved = moveStage(withTwo, 1, 0);
    expect(moved.map((s) => s.label)).toEqual(["Stage 2", "Start"]);
    expect(moved[0].inputArtifacts).toEqual([]);
    expect(moved[1].inputArtifacts).toEqual([moved[0].outputArtifact]);
  });

  it("keeps at least one stage when deleting", () => {
    const only = blankDocument().stages;
    expect(removeStage(only, 0)).toHaveLength(1);
    const two = addStage(only);
    expect(removeStage(two, 0).map((s) => s.label)).toEqual(["Stage 2"]);
  });

  it("shows gallery defaults in the live preview", () => {
    const preview = documentToPreview(blankDocument());
    expect(preview.name).toBe("Untitled recipe");
    expect(preview.source).toBe("user");
    expect(preview.starters[0].label).toBe("Begin");
    expect(preview.duration).toBe("A sitting or two");
  });

  it("asks for a name before a blank recipe can be saved", () => {
    const report = previewValidate(blankDocument());
    expect(report.ok).toBe(false);
    expect(report.issues.some((issue) => issue.field === "name" && issue.plain === "Give this recipe a name.")).toBe(true);
  });
});
