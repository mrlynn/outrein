import { act, cleanup, render } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

let up = false;
let asked = 0;
const model = (key: string, backendName: string, place: string) => ({
  key, name: key.split("::")[1], backendId: key.split("::")[0], backendName, size: 1, loaded: false, fit: null, family: null, place,
});

/** Enough of the app's native side to open it. Anything else is refused. */
function answer(command: string): unknown {
  if (command === "list_models") {
    asked++;
    const others = [model("engine::small", "Built-in", "thisMac"), model("openrouter::far", "OpenRouter", "cloud")];
    return up
      ? { models: [...others, model("ollama::mine", "Ollama", "thisMac")], unreachable: [] }
      : { models: others, unreachable: [{ backendId: "ollama", backendName: "Ollama", error: "Connection timed out." }] };
  }
  if (command === "get_tool_mode") return "auto";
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

// Minutes of waiting pass here, each redrawing the whole app.
vi.setConfig({ testTimeout: 30_000 });

const { default: App } = await import("./App");
const { FeaturesProvider } = await import("./features");

const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
/** The app saves the model it is on whenever that changes. */
const chosen = () => localStorage.getItem("outrein.lastModel");

beforeEach(() => {
  vi.useFakeTimers();
  up = false;
  asked = 0;
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
  localStorage.setItem("outrein.lastModel", "ollama::mine");
  return () => {
    cleanup();
    vi.useRealTimers();
  };
});

const open = async () => {
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await pass(100);
};

it("asks a server that didn't answer again, and keeps the model chosen", async () => {
  await open();
  expect(chosen()).toBe("ollama::mine");
  up = true;
  const before = asked;
  await pass(2_500);
  expect(asked).toBe(before + 1);
  expect(chosen()).toBe("ollama::mine");
  await pass(60_000);
  expect(asked).toBe(before + 1);
});

it("stops asking after a while, then looks again when the person comes back", async () => {
  await open();
  await pass(40_000);
  const before = asked;
  await pass(60_000);
  expect(asked).toBe(before);
  expect(chosen()).toBe("engine::small");
  act(() => void window.dispatchEvent(new Event("focus")));
  await pass(100);
  expect(asked).toBe(before + 1);
});
