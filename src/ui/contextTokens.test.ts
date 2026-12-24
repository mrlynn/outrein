import { describe, expect, it } from "vitest";
import { chipLabel, formatTokens } from "./contextTokens";

describe("context token labels", () => {
  it("writes compact counts for the chip", () => {
    expect(formatTokens(840)).toBe("840");
    expect(formatTokens(6200)).toBe("6.2k");
    expect(formatTokens(8000)).toBe("8k");
    expect(chipLabel(6200, 8000)).toBe("6.2k of 8k");
  });
});
