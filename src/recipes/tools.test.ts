import { describe, expect, it } from "vitest";
import { toolLabel, toolsLine } from "./tools";

describe("recipe tool labels", () => {
  it("uses a human label instead of the raw id", () => {
    expect(toolLabel("load_skill")).toBe("Load a stage's instructions");
    expect(toolLabel("save_stage_result")).toBe("Save this stage's result");
    expect(toolLabel("read_file")).toBe("Read a file");
  });

  it("joins friendly names for the import preview", () => {
    expect(toolsLine(["load_skill", "save_stage_result"])).toBe(
      "Load a stage's instructions, Save this stage's result",
    );
    expect(toolsLine([])).toBe("This recipe uses no extra tools.");
  });
});
