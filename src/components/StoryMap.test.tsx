import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { StoryMap } from "./StoryMap";
import { SAMPLE_MAP } from "../recipes/fixture";

describe("StoryMap", () => {
  it("shows movements, threads, and stanza openings", async () => {
    const user = userEvent.setup();
    render(<StoryMap map={SAMPLE_MAP} />);
    expect(screen.getByText("Morning")).toBeTruthy();
    expect(screen.getByText("The stair")).toBeTruthy();
    expect(screen.getByText("The morning light across the bay")).toBeTruthy();
    expect(screen.getAllByText("words left unsaid").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: /Morning/ }));
    expect(screen.getByText("The morning light across the bay")).toBeTruthy();
    expect(screen.queryByText("You left a cup beside the stair")).toBeNull();
  });
});
