import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

let labOn = false;

/** Enough of the app's native side to open Home. Anything else is refused. */
function answer(command: string): unknown {
  switch (command) {
    case "list_models":
      return {
        models: [{ key: "ollama::qwen3:8b", name: "qwen3:8b", backendId: "ollama", backendName: "Ollama", size: 1, loaded: true, fit: null, family: null }],
        unreachable: [],
      };
    case "get_ui_lab":
      return labOn;
    case "get_tool_mode":
      return "auto";
    case "model_vision":
      return { sees: false };
    case "get_memory_settings":
      return { name: "" };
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
  labOn = false;
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
});

async function openHome() {
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await screen.findByRole("button", { name: "Listen to a call" });
}

it("hides Compare models on Home when Lab is off", async () => {
  labOn = false;
  await openHome();
  await waitFor(() => expect(screen.queryByRole("button", { name: "Compare models" })).toBeNull());
  expect(screen.getByRole("button", { name: "Listen to a call" })).toBeTruthy();
});

it("shows Compare models on Home when Lab is on", async () => {
  labOn = true;
  await openHome();
  expect(await screen.findByRole("button", { name: "Compare models" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Listen to a call" })).toBeTruthy();
});
