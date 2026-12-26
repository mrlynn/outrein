import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";
import { subscribePipEnv } from "./art/pip/pipEnv";

/** Enough of the app's native side to open Home with living Pips. */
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
    case "low_power_mode":
      return false;
    case "get_usage_sharing":
      return { enabled: false, sends: true, ask: false, next: null, last: null, canForget: false, forgetting: false };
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
});

it("opens the Tauri shell with several Pips and settles", async () => {
  let emits = 0;
  const stop = subscribePipEnv(() => {
    emits += 1;
  });
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  expect(await screen.findByRole("button", { name: "Listen to a call" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Toggle sidebar" })).toBeTruthy();
  await waitFor(() => {
    expect(document.querySelectorAll(".pip").length).toBeGreaterThanOrEqual(2);
  });
  const afterOpen = emits;
  await new Promise((resolve) => setTimeout(resolve, 250));
  expect(emits - afterOpen).toBeLessThan(8);
  expect(screen.queryByText("This view could not be shown.")).toBeNull();
  expect(screen.getByRole("button", { name: "Listen to a call" })).toBeTruthy();
  stop();
});
