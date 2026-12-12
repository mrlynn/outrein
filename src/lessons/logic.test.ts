import { describe, expect, it } from "vitest";
import { BUILTIN_PACK } from "./builtin";
import { destinationFor, gradeChoice, progressLabel } from "./logic";

describe("lesson destinations", () => {
  it("opens the lab with two temperatures and still opens when no model is installed", () => {
    const destination = destinationFor(
      "lab",
      { dial: "temperature", temperatureA: 0, temperatureB: 1, repetitions: 3 },
      2,
    );
    expect(destination.section).toBe("test");
    expect(destination.tab).toBe("lab");
    expect(destination.preset?.temperatureA).toBe(0);
    expect(destination.preset?.temperatureB).toBe(1);
    expect(destination.note).toBeNull();

    const empty = destinationFor("fingerprint", null, 0);
    expect(empty.section).toBe("explore");
    expect(empty.note).toMatch(/No model is installed/);
    expect(empty.note).toMatch(/still opens/);
  });

  it("turns the energy column on for the leaderboard lesson", () => {
    const destination = destinationFor("board", { showEnergy: true }, 1);
    expect(destination.tab).toBe("board");
    expect(destination.preset?.showEnergy).toBe(true);
  });

  it("grades a check without treating a blank as an answer", () => {
    expect(gradeChoice("words", null)).toBe("pending");
    expect(gradeChoice("words", "context")).toBe("wrong");
    expect(gradeChoice("words", "words")).toBe("right");
  });

  it("counts finished lessons in the built-in pack", () => {
    expect(BUILTIN_PACK.lessons).toHaveLength(6);
    expect(progressLabel(BUILTIN_PACK, [])).toBe("0 of 6");
    expect(
      progressLabel(BUILTIN_PACK, [
        { lessonId: "temperature", progress: { schema: 1, step: 2, completed: true, answers: { check: "words" } } },
      ]),
    ).toBe("1 of 6");
  });
});
