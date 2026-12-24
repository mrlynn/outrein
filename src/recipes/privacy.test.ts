import { describe, expect, it } from "vitest";
import { privacySummary } from "./privacy";

describe("privacy summary", () => {
  it("starts every clause with a capital letter", () => {
    expect(
      privacySummary({
        localOnly: true,
        allowWeb: false,
        allowShell: false,
        excludeSleep: true,
        excludeGlobalMemory: true,
      }),
    ).toBe("Stays on this Mac. No web. No shell. Sleep stays out. Global memory stays out.");
  });
});
