import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { laneOf } from "../runLanes";

const saveHook = vi.fn();
const removeHook = vi.fn();
const testHook = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      saveHook: (...args: unknown[]) => saveHook(...args),
      removeHook: (...args: unknown[]) => removeHook(...args),
      testHook: (...args: unknown[]) => testHook(...args),
    },
  };
});

const { HooksSection } = await import("./HooksSection");

const guard = {
  id: "h1",
  event: "preToolUse" as const,
  matcher: "run_shell",
  command: "./guard.sh",
  timeoutSecs: 30,
  enabled: true,
  createdAt: "",
};

describe("Hooks settings", () => {
  it("adds, tests and removes hooks", async () => {
    const user = userEvent.setup();
    saveHook.mockResolvedValue({ ...guard, id: "h2", event: "turnStop", matcher: "", command: "say done" });
    removeHook.mockResolvedValue(undefined);
    testHook.mockResolvedValue({ input: "{}", title: "Hook · before run_shell · deny", body: "$ ./guard.sh\nexit 2 · 4 ms" });
    render(<HooksSection workspace="/tmp/ws" fixture={{ enabled: true, hooks: [guard] }} />);
    expect(screen.getByText("./guard.sh", { exact: false, selector: "td" })).toBeTruthy();

    await user.click(screen.getByRole("combobox", { name: "When the hook runs" }));
    await user.click(screen.getByRole("option", { name: "Turn stop" }));
    expect(screen.queryByRole("textbox", { name: "Tool names" })).toBeNull();
    await user.type(screen.getByRole("textbox", { name: "Hook command" }), "say done");
    await user.click(screen.getByRole("button", { name: "Add hook" }));
    expect(saveHook).toHaveBeenCalledWith({ event: "turnStop", matcher: "", command: "say done" });
    expect(screen.getByText("say done", { exact: false, selector: "td" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Test ./guard.sh" }));
    expect(testHook).toHaveBeenCalledWith("h1", "/tmp/ws");
    expect(await screen.findByText("Hook · before run_shell · deny")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Remove ./guard.sh" }));
    expect(removeHook).toHaveBeenCalledWith("h1");
  });

  it("puts hook runs on the tool lane in Runs", () => {
    expect(laneOf("hook")).toBe("tool");
  });
});
