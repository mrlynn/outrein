import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SettingsDialog } from "./SettingsDialog";

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listBackends: async () => [],
      listToolSettings: async () => [],
      getRuntimeSettings: async () => ({
        vramBudget: "auto",
        keepAlive: "15m",
        detectedVramGb: 24,
        embeddingModel: "",
        shellSandbox: false,
        shellSandboxActive: false,
        shellSandboxNote: "",
        tokenLens: true,
        powerWatts: "",
        powerWattsEffective: 20,
        powerSource: "estimated",
        powerDetail: "",
        powerChip: "",
        usdPerKwh: 0.16,
        prices: { asOf: "", models: [], note: "" },
        pricesCustom: false,
      }),
      listEmbeddingModels: async () => [],
      listMcpServers: async () => [],
      getWebSearch: async () => ({ provider: "off", url: "", apiKey: "", results: 5 }),
    },
  };
});

describe("Settings", () => {
  it("names the MCP and web search tab Servers & Search", async () => {
    render(<SettingsDialog open onClose={() => {}} workspace={null} initialTab="mcp" />);
    const tab = await screen.findByRole("tab", { name: "Servers & Search" });
    expect(tab.textContent).toContain("Servers");
    expect(tab.textContent).not.toContain("Search");
    expect(screen.queryByRole("tab", { name: "Connections" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Servers & Search" })).toBeTruthy();
    expect(screen.getByText("MCP servers and web search. Calendar, Reminders and other apps are on Connect apps.")).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Advanced" })).toBeTruthy();
  });
});
