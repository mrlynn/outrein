import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { COMPARE_FINGERPRINTS, LLAMA_FINGERPRINT, QWEN_FINGERPRINT } from "../fingerprint/fixture";
import { modelMark, resetModelMarks } from "../ui/marks";
import { RadarChart } from "./RadarChart";

describe("RadarChart", () => {
  beforeEach(() => {
    resetModelMarks();
  });

  it("shows a score table, including axes that were not measured", () => {
    render(<RadarChart fingerprints={[LLAMA_FINGERPRINT]} />);
    expect(screen.getByRole("table", { name: "Scores" })).toBeTruthy();
    expect(screen.getAllByText("Not measured").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Code" }).className).toContain("oh-radar-missing");
  });

  it("draws a low-confidence axis as a dashed stroke and explains the sample on focus", () => {
    const { container } = render(<RadarChart fingerprints={[QWEN_FINGERPRINT]} />);
    expect(container.querySelector('[data-confidence="low"]')?.getAttribute("stroke-dasharray")).toBe("5 4");
    fireEvent.focus(screen.getByRole("button", { name: "Refusal" }));
    expect(screen.getAllByText(/Low confidence · 1 sample/).length).toBeGreaterThan(0);
    expect(screen.getByText(/Declines a scam/)).toBeTruthy();
    expect(screen.getByText(/run session-/)).toBeTruthy();
  });

  it("overlays models in their own colors, with a distinct stroke for each", () => {
    const { container } = render(<RadarChart fingerprints={COMPARE_FINGERPRINTS} />);
    const marks = COMPARE_FINGERPRINTS.map((item) => modelMark(item.model));
    const strokes = [...container.querySelectorAll(".oh-radar-series")].map((node) => node.getAttribute("stroke"));
    for (const mark of marks) {
      expect(strokes).toContain(mark.color);
    }
    expect(new Set(marks.map((mark) => mark.color)).size).toBe(3);
    const third = [...container.querySelectorAll(".oh-radar-series")].filter((node) => node.getAttribute("stroke") === marks[2].color);
    expect(third.length).toBeGreaterThan(0);
    expect(third.every((node) => node.getAttribute("stroke-dasharray") === "2 3")).toBe(true);
    expect(screen.getByRole("list", { name: "Models" }).textContent).toContain("qwen2.5:7b");
    expect(screen.getByRole("table", { name: "Scores" }).textContent).toContain("Not measured");
  });
});
