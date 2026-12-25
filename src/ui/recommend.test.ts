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

  it("starts every Mac with the small model and offers larger ones where they fit", () => {
    const names = (gb: number) => recommendModels(gb * GB).map((r) => r.name);
    expect(names(8)).toEqual(["qwen3.5:4b"]);
    expect(names(16)).toEqual(["qwen3.5:4b", "qwen3.5:9b"]);
    expect(names(24)).toEqual(["qwen3.5:4b", "gemma4:12b", "qwen3.5:9b"]);
    expect(names(48)).toEqual(names(24));
  });

  it("downloads Gemma with the file that lets it see pictures", () => {
    const gemma = recommendModels(24 * GB)[1].gguf;
    expect(gemma.files).toEqual(["gemma-4-12b-it-qat-q4_0.gguf", "mmproj-gemma-4-12b-it-qat-q4_0.gguf"]);
    expect(gemma.sizeBytes).toBe(6_975_879_296 + 175_115_616);
  });

  it("treats unknown memory as 16 GB", () => {
    expect(recommendModels(null)).toEqual(recommendModels(16 * GB));
  });
});
