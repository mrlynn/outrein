import { expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { HandoffSection } from "./HandoffSection";

it("is off until switched on", () => {
  render(<HandoffSection fixture={{ unattended: false }} />);
  const toggle = screen.getByRole("switch", { name: /bigger model/ }) as HTMLInputElement;
  expect(toggle.checked).toBe(false);
  fireEvent.click(toggle);
  expect(toggle.checked).toBe(true);
});
