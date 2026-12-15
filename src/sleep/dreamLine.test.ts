import { describe, expect, it } from "vitest";
import { dreamLine } from "./dreamLine";

describe("dreamLine", () => {
  it("takes the first sentence of the summary", () => {
    expect(dreamLine({ summary: "Three chats point to the same streaming bug. Filed 4 facts.", pending: 0 })).toBe(
      "Three chats point to the same streaming bug.",
    );
  });
  it("shortens a long sentence", () => {
    const line = dreamLine({ summary: "word ".repeat(60), pending: 0 });
    expect(line.length).toBeLessThanOrEqual(108);
    expect(line.endsWith("…")).toBe(true);
  });
  it("falls back to the review count", () => {
    expect(dreamLine({ summary: "", pending: 2 })).toBe("2 memory changes to review.");
  });
});
