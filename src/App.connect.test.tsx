import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

const calls: { command: string; args: Record<string, unknown> }[] = [];
let models: unknown[] = [];

/** Enough of the app's native side to open it. Anything else is refused. */
function answer(command: string): unknown {
  switch (command) {
    case "list_models":
      return { models, unreachable: [] };
    case "get_tool_mode":
      return "auto";
    case "model_vision":
      return { sees: false };
    case "get_connected_apps":
      return {
        supported: false,
        apps: [],
        web: [{ app: "github", name: "GitHub", on: true, ready: true, signedOut: false }],
      };
    case "create_conversation":
      return { id: "c1", title: "New Chat", model: null, workspace: null, profileId: null, createdAt: "2026-12-25", updatedAt: "2026-12-25" };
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
    invoke: async (command: string, args: Record<string, unknown> = {}) => {
      calls.push({ command, args });
      return answer(command);
    },
  },
});

const { default: App } = await import("./App");
const { FeaturesProvider } = await import("./features");

const QUESTION = "What are my open issues on GitHub?";

async function pressQuestion() {
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  await userEvent.click(await screen.findByRole("button", { name: "Library" }));
  await userEvent.click(await screen.findByText("Connect apps"));
  await userEvent.click(await screen.findByRole("button", { name: QUESTION }));
}
const sent = () => calls.filter((c) => c.command === "send_message");

beforeEach(() => {
  calls.length = 0;
  localStorage.clear();
  localStorage.setItem(ONBOARDED_KEY, "1");
});

it("asks a connected app's suggested question in a new chat, once", async () => {
  models = [{ key: "ollama::m", name: "m", backendId: "ollama", backendName: "Ollama", size: 1, loaded: true, fit: null, family: null }];
  await pressQuestion();
  await waitFor(() => expect(sent()).toHaveLength(1));
  expect(sent()[0].args).toMatchObject({ conversationId: "c1", content: QUESTION, useTools: true });
});

it("leaves the question in the box when there is no model to ask", async () => {
  models = [];
  await pressQuestion();
  expect(await screen.findByDisplayValue(QUESTION)).toBeTruthy();
  expect(sent()).toHaveLength(0);
});
