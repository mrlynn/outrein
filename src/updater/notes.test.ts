import { describe, expect, it } from "vitest";
import { safeNotesHref } from "./notes";

describe("safeNotesHref", () => {
  it("keeps web and mail links", () => {
    expect(safeNotesHref("https://github.com/mrlynn/outrein/blob/main/CHANGELOG.md")).toBe(
      "https://github.com/mrlynn/outrein/blob/main/CHANGELOG.md",
    );
    expect(safeNotesHref("http://example.com/notes")).toBe("http://example.com/notes");
    expect(safeNotesHref("mailto:hello@example.com")).toBe("mailto:hello@example.com");
  });

  it("drops javascript, data, and relative links", () => {
    expect(safeNotesHref("javascript:alert(1)")).toBeNull();
    expect(safeNotesHref("data:text/html,hi")).toBeNull();
    expect(safeNotesHref("/docs/updater.md")).toBeNull();
    expect(safeNotesHref("#section")).toBeNull();
    expect(safeNotesHref("")).toBeNull();
    expect(safeNotesHref(null)).toBeNull();
  });
});
