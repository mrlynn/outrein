import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { HomeView } from "./HomeView";

describe("HomeView", () => {
  it("greets, runs quick actions and opens the Dream Journal line", async () => {
    const user = userEvent.setup();
    const compare = vi.fn();
    const open = vi.fn();
    render(
      <HomeView
        composer={<textarea aria-label="Message" />}
        actions={[{ id: "compare", label: "Compare models", icon: null, onClick: compare }]}
        dream={{ line: "Three chats point to the same streaming bug.", onOpen: open }}
      />,
    );
    expect(screen.getByRole("heading", { name: "Where should we pick up?" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Compare models" }));
    expect(compare).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: /Dream Journal: Three chats/ }));
    expect(open).toHaveBeenCalled();
  });

  it("leaves out the Dream Journal line when there is nothing new", () => {
    render(<HomeView composer={null} dream={null} />);
    expect(screen.queryByText("Dream Journal")).toBeNull();
  });
});
