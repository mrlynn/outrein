import { describe, expect, it } from "vitest";
import { classifyFailure } from "./failures";

describe("classifyFailure", () => {
  it("names no network and one fix", () => {
    const f = classifyFailure("Could not reach Hugging Face: dns error");
    expect(f.kind).toBe("network");
    expect(f.fix).toMatch(/internet/i);
  });

  it("names a full disk", () => {
    expect(classifyFailure("Needs 5.0 GB free to download x; this Mac has 1.0 GB free.").kind).toBe("disk");
    expect(classifyFailure("Not enough disk space to finish. macOS was expected to clear some, but didn't free enough.").kind).toBe("disk");
  });

  it("names an interrupted download", () => {
    expect(classifyFailure("Download stopped. Start it again to pick up where it left off.").kind).toBe("interrupted");
  });

  it("names a sidecar that didn't start", () => {
    expect(classifyFailure("The engine failed to start").kind).toBe("engine");
  });
});
