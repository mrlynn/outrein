import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { QuitConfirm } from "./QuitConfirm";
import { QUIT_JOBS } from "../ui/activityFeedFixture";

describe("Quit confirm", () => {
  it("lists running work and can keep going or quit", async () => {
    const onStay = vi.fn();
    const onQuit = vi.fn();
    render(<QuitConfirm jobs={QUIT_JOBS} onStay={onStay} onQuit={onQuit} />);
    expect(screen.getByRole("heading", { name: "Quit Outrein?" })).toBeTruthy();
    expect(screen.getByText("Ratchet on Garden")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Keep working" }));
    expect(onStay).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Quit" }));
    expect(onQuit).toHaveBeenCalled();
  });

  it("keeps working when Escape closes the sheet", async () => {
    const onStay = vi.fn();
    render(<QuitConfirm jobs={QUIT_JOBS} onStay={onStay} onQuit={() => {}} />);
    await userEvent.keyboard("{Escape}");
    expect(onStay).toHaveBeenCalled();
  });
});
