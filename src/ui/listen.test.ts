import { describe, expect, it } from "vitest";
import { CALL } from "../listen.fixture";
import { stamp, transcriptText, withLine } from "./listen";

describe("a call's lines", () => {
  it("puts a line that arrives late where it was said, once", () => {
    const [a, b, c] = CALL.lines;
    const lines = withLine([a, c], b);
    expect(lines).toEqual([a, b, c]);
    expect(withLine(lines, b)).toBe(lines);
  });

  it("copies as times, names and words", () => {
    expect(transcriptText({ ...CALL, lines: CALL.lines.slice(1, 2) })).toBe("[19:17] You: Then let's give it the extra week.");
  });

  it("counts hours only when there are some", () => {
    expect([0, 65, 3725].map(stamp)).toEqual(["00:00", "01:05", "1:02:05"]);
  });
});
