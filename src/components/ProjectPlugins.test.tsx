import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PROJECT_PLUGINS } from "../plugins/fixture";

afterEach(() => cleanup());

const setPluginInProject = vi.fn(() => Promise.resolve(PROJECT_PLUGINS.plugins[1].installed));
const addMarketplace = vi.fn(() => Promise.resolve({}));
const pluginBudget = vi.fn(() => Promise.resolve(PROJECT_PLUGINS.budget));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listPlugins: () => Promise.resolve(PROJECT_PLUGINS.plugins),
      pluginBudget: (...a: unknown[]) => pluginBudget(...(a as [])),
      pluginSuggestions: () => Promise.resolve(PROJECT_PLUGINS.suggestions),
      setPluginInProject: (...a: unknown[]) => setPluginInProject(...(a as [])),
      addMarketplace: (...a: unknown[]) => addMarketplace(...(a as [])),
      listMarketplaces: () => Promise.resolve([]),
    },
  };
});

const { ProjectPlugins } = await import("./ProjectPlugins");

describe("Project plugins card", () => {
  it("switches plugins for this project and offers what the folder asks for", async () => {
    const user = userEvent.setup();
    render(<ProjectPlugins projectId="pp1" model="qwen3:8b" version="1" />);
    const list = await screen.findByRole("list", { name: "Plugins in this project" });
    expect(pluginBudget).toHaveBeenCalledWith("pp1", "qwen3:8b");
    // Release Kit is on everywhere but Breakout; Web Research only in Breakout.
    const kit = within(list).getByRole("switch", { name: "Release Kit in this project" }) as HTMLInputElement;
    const web = within(list).getByRole("switch", { name: "Web Research in this project" }) as HTMLInputElement;
    expect(kit.checked).toBe(true);
    expect(web.checked).toBe(false);
    await user.click(kit);
    expect(setPluginInProject).toHaveBeenCalledWith("release-kit", "pp1", false);

    const offer = screen.getByRole("alert", { name: "Suggested by the folder" });
    expect(within(offer).getByText("commit-commands@claude-plugins-official")).toBeTruthy();
    await user.click(within(offer).getByRole("button", { name: "Turn on here" }));
    expect(setPluginInProject).toHaveBeenCalledWith("web-research", "pp1", true);
    await user.click(within(offer).getByRole("button", { name: "Add its marketplace" }));
    expect(addMarketplace).toHaveBeenCalledWith("acme/agent-plugins");
    expect(within(offer).getByRole("button", { name: "Install…" })).toBeTruthy();
  });
});
