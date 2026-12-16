import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  MARKETS_PREVIEW,
  PLUGIN_BUDGET,
  PLUGIN_INSTALL_PREVIEW,
  PLUGIN_PROJECTS,
  PLUGINS_PREVIEW,
  SERVERS_PREVIEW,
  SKILLS_PREVIEW,
} from "../plugins/fixture";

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
const setPluginHooks = vi.fn(() => Promise.resolve());
const setPluginAgents = vi.fn(() => Promise.resolve());
const previewMarketplacePlugin = vi.fn(() =>
  Promise.resolve({ ...PLUGIN_INSTALL_PREVIEW, serversOn: [], marketplace: "db-tools@example-plugins" }),
);
const addMarketplace = vi.fn(() => Promise.resolve(MARKETS_PREVIEW[0]));
const configurePlugin = vi.fn(() => Promise.resolve(PLUGINS_PREVIEW[0].installed));
const setPluginScope = vi.fn(() => Promise.resolve(PLUGINS_PREVIEW[0].installed));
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
      configurePlugin: (...a: unknown[]) => configurePlugin(...(a as [])),
      listMarketplaces: () => Promise.resolve(MARKETS_PREVIEW),
      listMcpServers: () => Promise.resolve(SERVERS_PREVIEW),
      getSkillSettings: () => Promise.resolve({ enabled: true, skills: SKILLS_PREVIEW }),
      addMarketplace: (...a: unknown[]) => addMarketplace(...(a as [])),
      previewMarketplacePlugin: (...a: unknown[]) => previewMarketplacePlugin(...(a as [])),
      setPluginHooks: (...a: unknown[]) => setPluginHooks(...(a as [])),
      setPluginAgents: (...a: unknown[]) => setPluginAgents(...(a as [])),
      setPluginScope: (...a: unknown[]) => setPluginScope(...(a as [])),
      listProjects: () => Promise.resolve(PLUGIN_PROJECTS),
      pluginBudget: () => Promise.resolve(PLUGIN_BUDGET),
    },
  };
});

const { PluginsSection } = await import("./PluginsSection");

/** Opens a plugin's details from its row and returns the details card. */
async function openDetails(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(await screen.findByRole("button", { name: `Open ${name}` }));
  const dialog = await screen.findByRole("dialog", { name });
  return within(dialog).getByRole("region", { name: `Plugin ${name}` });
}

describe("Plugins settings", () => {
  it("lists plugins in compact rows, and switches a plugin and a server from its details", async () => {
    const user = userEvent.setup();
    const onToolsChanged = vi.fn();
    render(<PluginsSection onToolsChanged={onToolsChanged} />);
    const list = await screen.findByRole("list", { name: "Your plugins" });
    // Plugins plus your own connectors on the All tab.
    expect(within(list).getByRole("listitem", { name: "Plugin Release Kit" })).toBeTruthy();
    expect(within(list).getByRole("listitem", { name: "Connector filesystem" })).toBeTruthy();
    const row = within(list).getByRole("listitem", { name: "Plugin Release Kit" });
    expect(within(row).getByText(/Skills, agents & hooks/)).toBeTruthy();
    await user.click(within(row).getByRole("switch", { name: "Enable Release Kit" }));
    expect(setPluginEnabled).toHaveBeenCalledWith("release-kit", false);

    const kit = await openDetails(user, "Release Kit");
    expect(within(kit).getByText("Running · 3 tools")).toBeTruthy();
    expect(within(kit).getByText("/release-notes")).toBeTruthy();
    expect(within(kit).getByText("release-kit:changelog-writer")).toBeTruthy();
    expect(within(kit).getByText(/Before Bash: /)).toBeTruthy();
    await user.click(within(kit).getByRole("switch", { name: "Hooks of Release Kit" }));
    expect(setPluginHooks).toHaveBeenCalledWith("release-kit", false);
    await user.click(screen.getByRole("button", { name: "Close details" }));

    const web = await openDetails(user, "Web Research");
    expect(within(web).getByText("Changed · stopped")).toBeTruthy();
    expect(within(web).getByText("Local")).toBeTruthy();
    await user.click(within(web).getByRole("switch", { name: "Run fetch" }));
    expect(setPluginServer).toHaveBeenCalledWith("web-research", "fetch", true);
    expect(onToolsChanged).toHaveBeenCalled();
  });

  it("filters by tab and search, and shows marketplace plugins in a grid", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    const grid = await screen.findByRole("list", { name: "Marketplace plugins" });
    // Installed entries show a check and can't be clicked.
    const kitCard = within(grid).getByRole("listitem", { name: "release-kit@example-plugins" });
    expect(within(kitCard).getByLabelText("Installed")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Connectors" }));
    const conns = await screen.findByRole("list", { name: "Your connectors" });
    expect(within(conns).getByRole("listitem", { name: "Connector filesystem" })).toBeTruthy();
    expect(within(conns).queryByRole("listitem", { name: "Plugin Release Kit" })).toBeNull();
    expect(screen.getByText("Connectors to add")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Skills" }));
    const skills = await screen.findByRole("list", { name: "Your skills" });
    expect(within(skills).getByRole("listitem", { name: "Skill /tdd" })).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "All" }));
    await user.type(screen.getByLabelText("Search plugins, connectors and skills"), "postgres");
    const found = await screen.findByRole("list", { name: "Marketplace plugins" });
    expect(within(found).getAllByRole("listitem")).toHaveLength(1);
    await user.click(within(found).getByRole("listitem", { name: "db-tools@example-plugins" }));
    expect(previewMarketplacePlugin).toHaveBeenCalledWith("example-plugins", "db-tools");
    expect(await screen.findByRole("dialog", { name: "Install Database Tools" })).toBeTruthy();
  });

  it("installs from GitHub with skills on and only the servers ticked", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    await user.click(await screen.findByRole("button", { name: "Add" }));
    await user.click(await screen.findByRole("menuitem", { name: "Plugin from GitHub or a folder…" }));
    await user.type(screen.getByLabelText("GitHub repository or folder"), "example/db-tools");
    await user.click(screen.getByRole("button", { name: "Look up" }));
    expect(previewPlugin).toHaveBeenCalledWith("example/db-tools");
    const dialog = await screen.findByRole("dialog", { name: "Install Database Tools" });
    // Servers start unticked; nothing runs until one is ticked.
    expect(within(dialog).getByText("Nothing will run.")).toBeTruthy();
    expect(within(dialog).getByText("npx -y @example/postgres-mcp")).toBeTruthy();
    expect(within(dialog).getByText("Downloads code when it starts")).toBeTruthy();
    expect(within(dialog).getByText("Needs Database URL")).toBeTruthy();
    // Settings come with defaults; the secret is masked.
    expect((within(dialog).getByLabelText(/Database URL/) as HTMLInputElement).type).toBe("password");
    expect((within(dialog).getByLabelText(/Row limit/) as HTMLInputElement).value).toBe("200");
    expect(within(dialog).getByText("hooks on SessionStart")).toBeTruthy();
    expect(within(dialog).getByText("db-tools:schema-reviewer")).toBeTruthy();
    expect(within(dialog).getByText("2 of 3 run here")).toBeTruthy();
    // Hooks start off, like servers.
    expect((within(dialog).getByRole("checkbox", { name: "Run its hooks" }) as HTMLInputElement).checked).toBe(false);

    await user.click(within(dialog).getAllByRole("button", { name: "Try it" })[0]);
    expect(tryPluginServer).toHaveBeenCalledWith("fixture", null, "sqlite", expect.objectContaining({ row_limit: 200 }));
    expect(await within(dialog).findByText("2 tools for the model: query, tables")).toBeTruthy();

    await user.click(within(dialog).getByRole("checkbox", { name: "Run sqlite" }));
    expect(within(dialog).getByText("1 server will run while the plugin is on.")).toBeTruthy();
    await user.click(within(dialog).getByRole("checkbox", { name: "Run postgres" }));
    expect(within(dialog).getByText("postgres will wait for its settings.")).toBeTruthy();
    await user.type(within(dialog).getByLabelText(/Database URL/), "postgres://db");
    expect(within(dialog).getByText("2 servers will run while the plugin is on.")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(installPlugin).toHaveBeenCalledWith("fixture", null, {
      skills: true,
      servers: ["sqlite", "postgres"],
      agents: true,
      hooks: false,
      marketplace: null,
      config: { database_url: "postgres://db", read_only: true, row_limit: 200, sqlite_folder: "" },
      scope: null,
    });
  });

  it("shows a server waiting for a setting and saves settings", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    const kit = await openDetails(user, "Release Kit");
    await user.click(within(kit).getByText("Needs GitHub token"));
    const dialog = await screen.findByRole("dialog", { name: "Release Kit settings" });
    expect((within(dialog).getByLabelText(/Release branch/) as HTMLInputElement).value).toBe("main");
    expect(within(dialog).getByText(/stay stopped until it’s filled in/)).toBeTruthy();
    await user.type(within(dialog).getByLabelText(/GitHub token/), "ghp_x");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(configurePlugin).toHaveBeenCalledWith("release-kit", {
      branch: "main",
      style: "keep-a-changelog",
      github_token: "ghp_x",
    });
  });

  it("browses a marketplace and installs a plugin from it", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    const kit = await screen.findByRole("listitem", { name: "Plugin Release Kit" });
    expect(within(kit).getByText("Update available")).toBeTruthy();
    expect(within(kit).getByText("@example-plugins")).toBeTruthy();
    await user.click(await screen.findByRole("button", { name: "Browse" }));
    const browse = await screen.findByRole("dialog", { name: "example-plugins" });
    const list = within(browse).getByRole("list", { name: "Plugins in example-plugins" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(5);
    // Installed and unsupported entries can't be installed again.
    expect(within(within(list).getByRole("listitem", { name: "release-kit@example-plugins" })).getByText("Installed")).toBeTruthy();
    expect(within(within(list).getByRole("listitem", { name: "ide-bridge@example-plugins" })).getByText("Can’t install here")).toBeTruthy();
    await user.type(within(browse).getByLabelText("Search plugins"), "postgres");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    await user.click(within(list).getByRole("button", { name: "Install…" }));
    expect(previewMarketplacePlugin).toHaveBeenCalledWith("example-plugins", "db-tools");
    const dialog = await screen.findByRole("dialog", { name: "Install Database Tools" });
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(installPlugin).toHaveBeenLastCalledWith("fixture", null, expect.objectContaining({ marketplace: "db-tools@example-plugins" }));
  });

  it("shows what plugins cost, warns past 40 tools, and keeps a plugin to some projects", async () => {
    const user = userEvent.setup();
    render(<PluginsSection />);
    expect(await screen.findByText(/47 tools in every request/)).toBeTruthy();
    expect(screen.getByText(/GitHub \(≈ 4\.7k tokens\)/)).toBeTruthy();
    const kit = await openDetails(user, "Release Kit");
    expect(within(kit).getByText("≈ 1.5k tokens · 3 tools")).toBeTruthy();
    await user.click(within(kit).getByRole("button", { name: "Everywhere but Breakout game" }));
    const dialog = await screen.findByRole("dialog", { name: "Where Release Kit is on" });
    await user.click(within(dialog).getByRole("radio", { name: "Only in these projects" }));
    await user.click(within(dialog).getByRole("checkbox", { name: "Breakout game" }));
    // Nothing picked: can't save.
    expect((within(dialog).getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(within(dialog).getByRole("checkbox", { name: "Garden" }));
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(setPluginScope).toHaveBeenCalledWith("release-kit", { mode: "only", projects: ["pp1"] });
    await user.click(await screen.findByRole("button", { name: "Close details" }));
    const web = await openDetails(user, "Web Research");
    expect(within(web).getByRole("button", { name: "Only in Breakout game" })).toBeTruthy();
  });
});
