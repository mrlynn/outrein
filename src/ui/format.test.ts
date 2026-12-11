import { describe, expect, it } from "vitest";
import { estimateKvBytes, estimateRunSeconds, formatDuration, formatEstimate, formatWhen } from "./format";

describe("formatDuration", () => {
  it("uses tenths under ten seconds and minutes after a minute", () => {
    expect(formatDuration(840)).toBe("0.8 s");
    expect(formatDuration(12_400)).toBe("12 s");
    expect(formatDuration(75_000)).toBe("1m 15s");
    expect(formatDuration(null)).toBe("");
  });
});

describe("formatWhen", () => {
  it("says Today for a timestamp on the same local day", () => {
    const now = new Date(2026, 11, 11, 15, 0, 0);
    const morning = new Date(2026, 11, 11, 8, 0, 0);
    expect(formatWhen(morning.toISOString(), now)).toMatch(/^Today, /);
  });
});

describe("estimates", () => {
  it("grows the cache with context and the run with probes and models", () => {
    expect(estimateKvBytes(7_000_000_000, 8192)).toBeGreaterThan(estimateKvBytes(7_000_000_000, 1024));
    expect(estimateRunSeconds(6, 2)).toBe(144);
    expect(formatEstimate(144)).toBe("about 2 minutes");
    expect(formatEstimate(0)).toBe("Pick a model and a probe");
  });
});
