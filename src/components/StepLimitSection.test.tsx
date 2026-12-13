import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { StepLimitSection } from "./StepLimitSection";

describe("StepLimitSection", () => {
  it("shows the saved limit and lets you pick another", () => {
    render(<StepLimitSection fixture={{ maxSteps: 50 }} />);
    const select = screen.getByRole("combobox");
    expect(select.textContent).toContain("50 steps (default)");
    fireEvent.mouseDown(select);
    fireEvent.click(within(screen.getByRole("listbox")).getByText("200 steps"));
    expect(screen.getByRole("combobox").textContent).toContain("200 steps");
  });

  it("keeps an unusual saved value visible", () => {
    render(<StepLimitSection fixture={{ maxSteps: 75 }} />);
    expect(screen.getByRole("combobox").textContent).toContain("75 steps");
  });
});
