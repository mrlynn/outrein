import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DeleteRecipeDialog } from "./DeleteRecipeDialog";
import { SAMPLE_COPY } from "../recipes/fixture";

describe("DeleteRecipeDialog", () => {
  it("offers to keep or delete in-progress runs", async () => {
    const user = userEvent.setup();
    const onDelete = vi.fn();
    render(<DeleteRecipeDialog recipe={SAMPLE_COPY} inProgressCount={1} onClose={() => {}} onDelete={onDelete} />);
    expect(screen.getByText(`Delete “${SAMPLE_COPY.name}”?`)).toBeTruthy();
    expect(screen.getByText(/moves to the Trash/)).toBeTruthy();
    expect(screen.getByText("1 run in progress")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Move to Trash" }));
    expect(onDelete).toHaveBeenCalledWith(false);
    await user.click(screen.getByRole("radio", { name: /Delete it too/ }));
    await user.click(screen.getByRole("button", { name: "Move to Trash" }));
    expect(onDelete).toHaveBeenLastCalledWith(true);
  });
});
