import { describe, expect, it } from "vitest";
import { ggufRequestFor, isTable, lacksTable, requestBytes } from "./engineGguf";

const f = (filename: string, size: number | null = 100, quant = "Q4_K_M") => ({ filename, size, quant });

describe("ggufRequestFor", () => {
  it("takes one file as it is", () => {
    const all = [f("Qwen3-8B-Q4_K_M.gguf"), f("Qwen3-8B-Q8_0.gguf", 200, "Q8_0")];
    expect(ggufRequestFor("Qwen/Qwen3-8B-GGUF", all[0], all)).toEqual({
      name: "Qwen3-8B-Q4_K_M",
      repo: "Qwen/Qwen3-8B-GGUF",
      files: ["Qwen3-8B-Q4_K_M.gguf"],
    });
  });

  it("takes every shard of a split model, and only that split", () => {
    const all = [
      f("Q4_K_M/big-Q4_K_M-00002-of-00002.gguf"),
      f("Q4_K_M/big-Q4_K_M-00001-of-00002.gguf"),
      f("Q8_0/big-Q8_0-00001-of-00003.gguf", 100, "Q8_0"),
    ];
    const req = ggufRequestFor("o/big-GGUF", all[0], all)!;
    expect(req.name).toBe("big-Q4_K_M");
    expect(req.files).toEqual(["Q4_K_M/big-Q4_K_M-00001-of-00002.gguf", "Q4_K_M/big-Q4_K_M-00002-of-00002.gguf"]);
    expect(requestBytes(req, all)).toBe(200);
  });

  it("brings the vision projector along, F16 first, and never offers it alone", () => {
    const all = [f("g-Q4_K_M.gguf"), f("mmproj-model-bf16.gguf", 50, "BF16"), f("mmproj-model-f16.gguf", 50, "F16")];
    expect(ggufRequestFor("o/g-GGUF", all[0], all)!.files).toEqual(["g-Q4_K_M.gguf", "mmproj-model-f16.gguf"]);
    expect(ggufRequestFor("o/g-GGUF", all[2], all)).toBeNull();
  });

  it("makes a safe engine name and knows when a size is missing", () => {
    const all = [f(".odd name!.gguf", null)];
    const req = ggufRequestFor("o/r", all[0], all)!;
    expect(req.name).toBe("odd-name-");
    expect(requestBytes(req, all)).toBeNull();
  });

  it("knows a lookup table, and a model published without one", () => {
    expect(isTable("ple/ple-Qwen4-35B-A3B-Q8_0.gguf")).toBe(true);
    expect(isTable("Qwen4-35B-A3B-PLE-IQ4_NL.gguf")).toBe(true);
    expect(isTable("Qwen4-35B-A3B-AD-IQ2_XS-PLE-00001-of-00002.gguf")).toBe(false);
    expect(isTable("sample-7B-Q4_K_M.gguf")).toBe(false);
    expect(lacksTable("Qwen4-35B-A3B-OBLITERATED-no-ple-Q4_K_XL.gguf")).toBe(true);
    expect(lacksTable("nople/Qwen4-35B-A3B-Q4_K_M.gguf")).toBe(true);
    expect(lacksTable("Qwen4-35B-A3B-Q4_K_M.gguf")).toBe(false);
    const table = f("ple-Qwen4.gguf");
    expect(ggufRequestFor("o/r", table, [table])).toBeNull();
  });
});
