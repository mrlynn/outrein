import { describe, expect, it } from "vitest";
import { recommendModels } from "./recommend";

const GB = 1024 ** 3;

describe("recommendModels", () => {
  it("picks Qwen3 8B for 16 GB, as guidance from size against memory", () => {
    expect(recommendModels(16 * GB)[0].name).toBe("qwen3:8b");
  });

  it("picks a small model under 12 GB", () => {
    expect(recommendModels(8 * GB)[0].name).toBe("qwen3:4b");
  });

  it("picks the larger default at 48 GB", () => {
    expect(recommendModels(48 * GB)[0].name).toBe("qwen3-coder:30b");
  });

  it("treats unknown memory as 16 GB", () => {
    expect(recommendModels(null)[0].name).toBe("qwen3:8b");
  });
});
