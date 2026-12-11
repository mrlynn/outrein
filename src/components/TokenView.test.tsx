import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { TokenView, divergenceFrom } from "./TokenView";
import { capitalLens, capitalTokens, SYDNEY_INDEX } from "../tokens/fixture";
import { confidenceBand, firstDivergence } from "../tokens/lens";

afterEach(() => {
  cleanup();
});

describe("token view", () => {
  it("tints low-confidence tokens more strongly and shows the legend", () => {
    render(<TokenView lens={capitalLens()} />);
    expect(screen.getByText("Sure")).toBeTruthy();
    expect(screen.getByText("Hesitated")).toBeTruthy();
    expect(screen.getByText(/how surprised the model was/)).toBeTruthy();
    const sydney = screen.getByRole("button", { name: /Sydney/ });
    const the = screen.getByRole("button", { name: /^The,/ });
    expect(sydney.className).toContain("oh-tok-3");
    expect(the.className).toContain("oh-tok-0");
    expect(confidenceBand(capitalTokens(" Sydney")[SYDNEY_INDEX].probability)).toBe(3);
    expect(screen.getByText(/Mean confidence/)).toBeTruthy();
    expect(screen.getByText(/Perplexity/)).toBeTruthy();
  });

  it("opens alternatives from the keyboard and closes with Escape", () => {
    render(<TokenView lens={capitalLens()} />);
    const group = screen.getByRole("group", { name: "Tokens" });
    const first = screen.getByRole("button", { name: /^The,/ });
    first.focus();
    fireEvent.keyDown(group, { key: "ArrowRight" });
    const capital = screen.getByRole("button", { name: /^capital,/ });
    expect(document.activeElement).toBe(capital);
    const sydney = screen.getByRole("button", { name: /Sydney/ });
    sydney.focus();
    fireEvent.keyDown(sydney, { key: "Enter" });
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("Canberra");
    expect(dialog.textContent).toMatch(/%/);
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("marks the first token where two replies diverge", () => {
    const left = capitalTokens(" Sydney");
    const right = capitalTokens(" Canberra");
    const hit = firstDivergence(left, right);
    expect(hit?.index).toBe(SYDNEY_INDEX);
    const mark = divergenceFrom(hit, "qwen", "llama");
    render(<TokenView lens={capitalLens()} divergeAt={mark?.index} divergeLabel={mark?.label} />);
    expect(screen.getByText(/First difference/)).toBeTruthy();
    expect(screen.getByText(/qwen/)).toBeTruthy();
    expect(document.querySelectorAll(".oh-diverge-mark").length).toBe(1);
    expect(firstDivergence(left, left)).toBeNull();
  });
});
