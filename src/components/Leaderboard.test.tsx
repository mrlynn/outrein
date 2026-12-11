import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SAMPLE_BOARD } from "../cards/fixture";
import { Leaderboard } from "./Leaderboard";

function models(): string[] {
  return screen.getAllByRole("row").slice(1).map((row) => row.textContent ?? "");
}

describe("hardware leaderboard", () => {
  it("sorts by tokens per second and keeps unknown speeds last", () => {
    render(<Leaderboard rows={SAMPLE_BOARD} />);
    fireEvent.click(screen.getByRole("button", { name: /Tokens per second/ }));
    const rows = models();
    expect(rows[0]).toMatch(/qwen2\.5:7b/);
    expect(rows[1]).toMatch(/llama3\.1:8b/);
    expect(rows[2]).toMatch(/mistral:7b/);
    expect(rows[3]).toMatch(/phi3:mini/);
    expect(rows[3]).toMatch(/unknown/);
  });

  it("keeps models that fit and score above the chosen line", () => {
    render(<Leaderboard rows={SAMPLE_BOARD} />);
    fireEvent.click(screen.getByRole("checkbox", { name: /Fits and scores above/ }));
    fireEvent.change(screen.getByLabelText("Minimum probe score"), { target: { value: "80" } });
    const rows = models();
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatch(/qwen2\.5:7b/);
    expect(rows[0]).not.toMatch(/mistral/);
  });
});
