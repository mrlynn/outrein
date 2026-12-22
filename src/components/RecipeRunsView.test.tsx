import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecipeRunsView } from "./RecipeRunsView";
import { SAMPLE_RUN } from "../recipes/fixture";

describe("RecipeRunsView", () => {
  it("lists a run and resumes it", async () => {
    const user = userEvent.setup();
    const onResume = vi.fn();
    render(
      <RecipeRunsView
        recipeName="Poetry Assistant"
        runs={[SAMPLE_RUN]}
        onBack={() => {}}
        onResume={onResume}
        onInspect={() => {}}
        onDelete={() => {}}
      />,
    );
    expect(screen.getByText("Poetry Assistant preview")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(onResume).toHaveBeenCalledWith(SAMPLE_RUN);
  });
});
