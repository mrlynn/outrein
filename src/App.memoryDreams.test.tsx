import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";
import { AWAKE } from "./sleep/useSleep";
import { NIGHT, NIGHTS } from "./sleep/fixture";

let pending = 0;

/** Enough of the app's native side to open Home, Memory and Dreams. */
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
    case "sleep_status":
      return AWAKE;
    case "sleep_pending_count":
      return pending;
    case "sleep_nights":
      return NIGHTS;
    case "sleep_night":
      return NIGHT;
    case "sleep_night_map":
      return null;
    case "ratchet_logbook":
      return [];
    case "list_memories":
      return [];
    case "list_projects":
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
  pending = 0;
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
});

async function openApp() {
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await screen.findByRole("button", { name: "Listen to a call" });
}

it("keeps Dream Journal off the top-level sidebar", async () => {
  await openApp();
  expect(screen.queryByRole("button", { name: "Dream Journal" })).toBeNull();
  expect(screen.queryByRole("button", { name: /Dream Journal,/ })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Library" }));
  expect(screen.getByRole("button", { name: "Memory" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Dream Journal" })).toBeNull();
  expect(screen.queryByRole("button", { name: /Dream Journal,/ })).toBeNull();
});

it("opens Memory on the Dreams tab from the palette", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.keyboard("{Meta>}k{/Meta}");
  await user.type(await screen.findByRole("textbox", { name: "Command" }), "Dream Journal");
  await user.click(await screen.findByRole("option", { name: /Dream Journal/ }));
  expect(await screen.findByRole("heading", { name: "Memory" })).toBeTruthy();
  expect(screen.getByRole("tab", { name: "Dreams" }).getAttribute("aria-selected")).toBe("true");
  expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-expanded")).toBe("true");
  expect(screen.getByRole("button", { name: "Memory" }).getAttribute("aria-current")).toBe("page");
});

it("opens Memory on the Dreams tab from Home", async () => {
  const user = userEvent.setup();
  await openApp();
  await user.click(await screen.findByRole("button", { name: /Dream Journal:/ }));
  expect(await screen.findByRole("heading", { name: "Memory" })).toBeTruthy();
  expect(screen.getByRole("tab", { name: "Dreams" }).getAttribute("aria-selected")).toBe("true");
});

it("bubbles unread dreams to the collapsed Library row", async () => {
  pending = 3;
  await openApp();
  await waitFor(() => expect(screen.getByRole("button", { name: "Library, something needs attention" })).toBeTruthy());
  expect(screen.queryByRole("button", { name: "Dream Journal" })).toBeNull();
  expect(screen.queryByRole("button", { name: /Dream Journal,/ })).toBeNull();
});
