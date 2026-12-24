import { describe, expect, it } from "vitest";
import list from "../../src-tauri/llama/recommended.json";
import { recommendModels } from "./recommend";

const GB = 1024 ** 3;

describe("recommendModels", () => {
  it("offers every size of Mac a model that passed the starter gate", () => {
    for (const gb of [8, 16, 24, 48, 128]) {
      const names = recommendModels(gb * GB).map((r) => r.name);
      expect(names.length).toBeGreaterThan(0);
      for (const name of names) expect(list.models.find((m) => m.name === name)?.proof?.passed).toBeGreaterThan(0);
    }
  });

  it("gives an 8 GB Mac Qwen3.5 4B, with the file the engine downloads", () => {
    expect(recommendModels(8 * GB)[0]).toMatchObject({ name: "qwen3.5:4b", gguf: { name: "Qwen3.5-4B-Q4_K_M", files: ["Qwen3.5-4B-Q4_K_M.gguf"] } });
  });

  it("treats unknown memory as 16 GB", () => {
    expect(recommendModels(null)).toEqual(recommendModels(16 * GB));
  });
});
