import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

/** Enough of the app's native side to open Home, Models, Memory and Settings. */
function answer(command: string): unknown {
  switch (command) {
    case "list_models":
      return {
        models: [{ key: "ollama::qwen3:8b", name: "qwen3:8b", backendId: "ollama", backendName: "Ollama", size: 1, loaded: true, fit: null, family: null }],
        unreachable: [],
      };
    case "get_ui_lab":
      return false;
    case "get_tool_mode":
      return "auto";
    case "model_vision":
      return { sees: false };
    case "get_memory_settings":
      return { name: "" };
    case "get_runtime_settings":
      return {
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
      };
    case "get_web_search":
      return { provider: "off", url: "", apiKey: "", results: 5 };
    case "sleep_status":
      return { state: "awake", nightId: null, startedAt: null, stage: null, detail: null, n: null, of: null, hypnogram: [], projects: [], waitingFor: 0, lastNight: null, note: null };
    case "sleep_pending_count":
      return 0;
    case "sleep_nights":
      return [];
    case "hub_search":
      return { fromCache: true, budgetGb: 24, budgetTypical: true, rows: [] };
    case "explore_library":
      return { installed: [], explainers: [], detectedVramGb: 24 };
    case "scan_local_models":
      return { models: [], folders: [] };
    case "machine_facts":
      return { memoryBytes: 24 * 1024 ** 3, freeBytes: 100 * 1024 ** 3 };
    case "downloaded_extras":
      return [];
    case "list_memories":
      return [];
    case "list_projects":
      return [];
    case "ratchet_logbook":
      return [];
  }
  if (command.startsWith("list_")) return [];
  if (command.startsWith("plugin:")) return 1;
  throw `no ${command}`;
}

let next = 1;
Object.assign(window, {
  ResizeObserver: class {
    observe() {}
    unobserve() {}
    disconnect() {}
  },
  isTauri: true,
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
  __TAURI_INTERNALS__: {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback: () => next++,
    unregisterCallback: () => {},
    convertFileSrc: (path: string) => path,
    invoke: async (command: string) => answer(command),
  },
});

const { default: App } = await import("./App");
const { FeaturesProvider } = await import("./features");

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
  Element.prototype.scrollIntoView = () => {};
});

async function openApp() {
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await screen.findByRole("button", { name: "Listen to a call" });
}

it("titles the Models screen Models, and still finds it as model hub", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.keyboard("{Meta>}k{/Meta}");
  await user.type(await screen.findByRole("textbox", { name: "Command" }), "model hub");
  await user.click(await screen.findByRole("option", { name: /Models/ }));
  expect(await screen.findByRole("heading", { name: "Models" })).toBeTruthy();
  expect(screen.queryByRole("heading", { name: "Model hub" })).toBeNull();
});

it("opens Settings › Servers & Search from the palette by the old Connections name", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.keyboard("{Meta>}k{/Meta}");
  await user.type(await screen.findByRole("textbox", { name: "Command" }), "connections");
  await user.click(await screen.findByRole("option", { name: /Servers & Search/ }));
  const tab = await screen.findByRole("tab", { name: "Servers & Search" });
  expect(tab.textContent).toContain("Servers");
  expect(screen.queryByRole("tab", { name: "Connections" })).toBeNull();
  expect(screen.getByRole("heading", { name: "Servers & Search" })).toBeTruthy();
});

it("still finds Servers & Search from the palette by search", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.keyboard("{Meta>}k{/Meta}");
  await user.type(await screen.findByRole("textbox", { name: "Command" }), "search");
  expect(await screen.findByRole("option", { name: /Servers & Search/ })).toBeTruthy();
});

it("opens Running now from the idle status line", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.click(await screen.findByRole("button", { name: /Show running work/ }));
  expect(await screen.findByRole("dialog", { name: "Running now" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Model settings" })).toBeTruthy();
});
