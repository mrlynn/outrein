import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PLUGIN_INSTALL_PREVIEW, PLUGINS_PREVIEW } from "../plugins/fixture";

afterEach(() => cleanup());

const setPluginEnabled = vi.fn(() => Promise.resolve());
const setPluginServer = vi.fn(() => Promise.resolve());
const setPluginSkills = vi.fn(() => Promise.resolve());
const removePlugin = vi.fn(() => Promise.resolve());
const previewPlugin = vi.fn(() => Promise.resolve({ ...PLUGIN_INSTALL_PREVIEW, serversOn: [] }));
const installPlugin = vi.fn(() => Promise.resolve(PLUGINS_PREVIEW[0].installed));
const tryPluginServer = vi.fn(() =>
  Promise.resolve({ tools: [{ name: "query", description: "" }, { name: "tables", description: "" }], error: null, stderr: [] }),
);
const discardPluginPreview = vi.fn(() => Promise.resolve());
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listPlugins: () => Promise.resolve(PLUGINS_PREVIEW),
      setPluginEnabled: (...a: unknown[]) => setPluginEnabled(...(a as [])),
      setPluginServer: (...a: unknown[]) => setPluginServer(...(a as [])),
      setPluginSkills: (...a: unknown[]) => setPluginSkills(...(a as [])),
      removePlugin: (...a: unknown[]) => removePlugin(...(a as [])),
      previewPlugin: (...a: unknown[]) => previewPlugin(...(a as [])),
      installPlugin: (...a: unknown[]) => installPlugin(...(a as [])),
      tryPluginServer: (...a: unknown[]) => tryPluginServer(...(a as [])),
      discardPluginPreview: (...a: unknown[]) => discardPluginPreview(...(a as [])),
    },
  };
});

const { PluginsSection } = await import("./PluginsSection");

describe("Plugins settings", () => {
  it("lists plugins with their servers, and switches a plugin and a server", async () => {
    const user = userEvent.setup();
    const onToolsChanged = vi.fn();
    render(<PluginsSection onToolsChanged={onToolsChanged} />);
    const list = await screen.findByRole("list", { name: "Installed plugins" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    const kit = within(list).getByRole("listitem", { name: "Plugin Release Kit" });
    expect(within(kit).getByText("Running · 3 tools")).toBeTruthy();
    expect(within(kit).getByText("/release-notes")).toBeTruthy();
    expect(within(kit).getByText(/Not used here yet: 1 agent/)).toBeTruthy();
    const web = within(list).getByRole("listitem", { name: "Plugin Web Research" });
    expect(within(web).getByText("Changed · stopped")).toBeTruthy();
    expect(within(web).getByText("Local")).toBeTruthy();

    await user.click(within(kit).getByRole("switch", { name: "Enable Release Kit" }));
    expect(setPluginEnabled).toHaveBeenCalledWith("release-kit", false);
    await user.click(within(web).getByRole("switch", { name: "Run fetch" }));
    expect(setPluginServer).toHaveBeenCalledWith("web-research", "fetch", true);
    expect(onToolsChanged).toHaveBeenCalled();
  });

  it("installs from GitHub with skills on and only the servers ticked", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    await user.click(await screen.findByRole("button", { name: "Add plugin…" }));
    await user.type(screen.getByLabelText("GitHub repository or folder"), "example/db-tools");
    await user.click(screen.getByRole("button", { name: "Look up" }));
    expect(previewPlugin).toHaveBeenCalledWith("example/db-tools");
    const dialog = await screen.findByRole("dialog", { name: "Install Database Tools" });
    // Servers start unticked; nothing runs until one is ticked.
    expect(within(dialog).getByText("Nothing will run.")).toBeTruthy();
    expect(within(dialog).getByText("npx -y @example/postgres-mcp")).toBeTruthy();
    expect(within(dialog).getByText("Downloads code when it starts")).toBeTruthy();
    expect(within(dialog).getByText("Needs settings: database_url")).toBeTruthy();
    expect(within(dialog).getByText("hooks")).toBeTruthy();

    await user.click(within(dialog).getAllByRole("button", { name: "Try it" })[0]);
    expect(tryPluginServer).toHaveBeenCalledWith("fixture", null, "sqlite");
    expect(await within(dialog).findByText("2 tools for the model: query, tables")).toBeTruthy();

    await user.click(within(dialog).getByRole("checkbox", { name: "Run sqlite" }));
    expect(within(dialog).getByText("1 server will run while the plugin is on.")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(installPlugin).toHaveBeenCalledWith("fixture", null, { skills: true, servers: ["sqlite"] });
  });
});
