import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DeleteRecipeRunDialog } from "./DeleteRecipeRunDialog";
import { SAMPLE_RESUME_RUN } from "../recipes/fixture";

describe("DeleteRecipeRunDialog", () => {
  it("names the run and keeps workspace files unless asked", async () => {
    const user = userEvent.setup();
    const onDelete = vi.fn();
    render(<DeleteRecipeRunDialog run={SAMPLE_RESUME_RUN} fileCount={1} onClose={() => {}} onDelete={onDelete} />);
    expect(screen.getByText("Delete “Poem for a friend”?")).toBeTruthy();
    expect(screen.getByText("This removes the conversation and the stage progress for this run.")).toBeTruthy();
    expect(screen.getByText(/Files it wrote in a workspace folder stay on disk/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Delete Run" }));
    expect(onDelete).toHaveBeenCalledWith(false);
    await user.click(screen.getByRole("checkbox", { name: "Also move those files to the Trash" }));
    await user.click(screen.getByRole("button", { name: "Delete Run" }));
    expect(onDelete).toHaveBeenLastCalledWith(true);
  });
});
