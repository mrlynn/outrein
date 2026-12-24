import { describe, expect, it } from "vitest";
import { skipMessage, TAP_REPO, TAP_SECRET } from "./push-cask.mjs";

describe("Homebrew tap push", () => {
  it("names the tap and the secret, and says how to add the token", () => {
    const msg = skipMessage();
    expect(TAP_REPO).toBe("mrlynn/homebrew-outrein");
    expect(TAP_SECRET).toBe("HOMEBREW_TAP_TOKEN");
    expect(msg).toContain("HOMEBREW_TAP_TOKEN is not set");
    expect(msg).toContain("Skipping the push to mrlynn/homebrew-outrein");
    expect(msg).toContain("Contents: Read and write");
    expect(msg).toContain("docs/install.md");
  });
});
