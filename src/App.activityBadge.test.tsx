import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

const calls: string[] = [];

/** Enough of the native side to open Home and switch Library pages. */
function answer(command: string): unknown {
  calls.push(command);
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
    case "activity_feed":
      return { running: [], needs: [], done: [], badge: 0 };
    case "activity_seen":
      return undefined;
    case "sleep_status":
      return { state: "awake", nightId: null, startedAt: null, stage: null, detail: null, n: null, of: null, hypnogram: [], projects: [], waitingFor: 0, lastNight: null, note: null };
    case "sleep_pending_count":
      return 0;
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
  calls.length = 0;
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
});

it("does not call activity_feed again just because the sidebar section changed", async () => {
  const user = userEvent.setup();
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await screen.findByRole("button", { name: "Listen to a call" });
  await waitFor(() => expect(calls.filter((c) => c === "activity_feed").length).toBeGreaterThan(0));
  const before = calls.filter((c) => c === "activity_feed").length;
  await user.click(screen.getByRole("button", { name: "Library" }));
  await user.click(screen.getByRole("button", { name: "Recipes" }));
  await screen.findByRole("heading", { name: "Recipes" });
  expect(calls.filter((c) => c === "activity_feed").length).toBe(before);
});
