import { describe, expect, it } from "vitest";
import { chipLabel, formatTokens } from "./contextTokens";

describe("context token labels", () => {
  it("writes compact counts for the chip", () => {
    expect(formatTokens(840)).toBe("840");
    expect(formatTokens(6200)).toBe("6.2k");
    expect(formatTokens(8000)).toBe("8k");
    expect(chipLabel(6200, 8000)).toBe("6.2k of 8k");
    expect(chipLabel(1000, 8192)).toBe("1k of 8.2k");
    expect(formatTokens(12800)).toBe("13k");
  });
});
