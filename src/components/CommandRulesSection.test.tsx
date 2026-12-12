import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { laneOf } from "../runLanes";

const addCommandRule = vi.fn();
const removeCommandRule = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      addCommandRule: (...args: unknown[]) => addCommandRule(...args),
      removeCommandRule: (...args: unknown[]) => removeCommandRule(...args),
    },
  };
});

const { CommandRulesSection } = await import("./CommandRulesSection");

describe("Shell command rules", () => {
  it("adds and removes rules", async () => {
    const user = userEvent.setup();
    addCommandRule.mockResolvedValue({ id: "r2", pattern: "rm -rf*", action: "deny", createdAt: "" });
    removeCommandRule.mockResolvedValue(undefined);
    render(<CommandRulesSection fixture={[{ id: "r1", pattern: "npm test *", action: "allow", createdAt: "" }]} />);
    expect(screen.getByText("npm test *", { selector: "td" })).toBeTruthy();

    await user.type(screen.getByRole("textbox", { name: "New command pattern" }), "rm -rf*");
    await user.click(screen.getByRole("combobox", { name: "Action for new rule" }));
    await user.click(screen.getByRole("option", { name: "Deny" }));
    await user.click(screen.getByRole("button", { name: "Add rule" }));
    expect(addCommandRule).toHaveBeenCalledWith("rm -rf*", "deny");
    expect(screen.getByText("rm -rf*", { selector: "td" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Remove npm test *" }));
    expect(removeCommandRule).toHaveBeenCalledWith("r1");
    expect(screen.queryByText("npm test *", { selector: "td" })).toBeNull();
  });

  it("puts matched rules on the tool lane in Runs", () => {
    expect(laneOf("permission")).toBe("tool");
  });
});
