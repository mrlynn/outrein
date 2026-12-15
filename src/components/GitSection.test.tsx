import { describe, expect, it } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { GitSection } from "./GitSection";

const fixture = {
  settings: { enabled: true, onMain: "ask" as const, trailer: "Assisted-by: OpenHarness ({model})", remote: true },
  gh: true,
};

describe("GitSection", () => {
  it("shows the saved choices and lets you change what happens on main", () => {
    render(<GitSection fixture={fixture} />);
    const select = screen.getByRole("combobox");
    expect(select.textContent).toContain("Ask once per chat");
    fireEvent.mouseDown(select);
    fireEvent.click(within(screen.getByRole("listbox")).getByText("Make a branch without asking"));
    expect(screen.getByRole("combobox").textContent).toContain("Make a branch without asking");
    expect(screen.getByLabelText("Credit line")).toHaveProperty("value", "Assisted-by: OpenHarness ({model})");
    expect(screen.getByText(/open as drafts with the GitHub CLI/)).toBeTruthy();
  });

  it("says when gh is missing", () => {
    render(<GitSection fixture={{ ...fixture, gh: false }} />);
    expect(screen.getByText(/which wasn't found/)).toBeTruthy();
  });
});
