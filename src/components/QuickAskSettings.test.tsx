import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

const view = {
  enabled: true,
  shortcut: "Alt+Space",
  model: "",
  menuBar: true,
  menuIcon: "pip",
  shortcutLabel: "⌥Space",
  shortcutError: null as string | null,
  shortcuts: [
    ["Alt+Space", "⌥Space"],
    ["Control+Space", "⌃Space"],
  ] as [string, string][],
};
const setQuickAsk = vi.fn();

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getAutoTitles: async () => true,
      getQuickAsk: async () => view,
      listModels: async () => ({ models: [], unreachable: [] }),
      setQuickAsk: (...a: unknown[]) => setQuickAsk(...a),
    },
  };
});

const { GeneralSection } = await import("./GeneralSection");

describe("Quick Ask settings", () => {
  it("changes the shortcut and shows why the system refused it", async () => {
    const user = userEvent.setup();
    setQuickAsk.mockResolvedValue({ ...view, shortcut: "Control+Space", shortcutLabel: "⌃Space", shortcutError: "Couldn't use ⌃Space: taken. Another app may already use it." });
    render(<GeneralSection />);
    expect((await screen.findByText(/Press ⌥Space in any app/)).textContent).toContain("⌘Return");
    await user.click(screen.getByRole("combobox", { name: "Shortcut" }));
    await user.click(screen.getByRole("option", { name: "⌃Space" }));
    await waitFor(() => expect(setQuickAsk).toHaveBeenCalledWith({ enabled: true, shortcut: "Control+Space", model: "", menuBar: true, menuIcon: "pip" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Another app may already use it");
  });
});
