import { act, fireEvent, render } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { SidebarPip } from "./SidebarPip";

it("cycles one bird through gestures, sleeps after inactivity and wakes on input", () => {
  vi.useFakeTimers();
  const { container, unmount } = render(<SidebarPip />);
  try {
    const brand = container.querySelector(".pip-brand")!;
    let delay = 30_000;
    for (const action of ["preen", "hop", "stretch", "sleep"]) {
      act(() => { vi.advanceTimersByTime(delay); });
      expect(brand.getAttribute("data-gesture")).toBe(action);
      expect(brand.childElementCount).toBe(1);
      act(() => { vi.advanceTimersByTime(1700); });
      delay = 30_000 - 1700;
      expect(brand.getAttribute("data-gesture")).toBe(action === "sleep" ? action : null);
    }
    fireEvent.keyDown(window, { key: "a" });
    expect(brand.hasAttribute("data-gesture")).toBe(false);
  } finally {
    unmount();
    vi.useRealTimers();
  }
});
