import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { ONBOARDED_KEY } from "./firstrun/FirstRun";

const calls: { command: string; args: Record<string, unknown> }[] = [];

/** Enough of the app's native side to talk with Pip. Anything else is refused. */
function answer(command: string): unknown {
  switch (command) {
    case "list_models":
      return { models: [{ key: "ollama::qwen3:8b", name: "qwen3:8b", backendId: "ollama", backendName: "Ollama", kind: "ollama" }], unreachable: [] };
    case "get_tool_mode":
      return "auto";
    case "dictate_problem":
      return null;
    case "dictate_start":
      return { id: 1, phase: "recording", since: 1, limitSeconds: 120 };
    case "dictate_barge_ready":
      return false;
    case "dictate_pip_talking":
      return null;
    case "speak_voices":
      return [];
    case "create_conversation":
      return { id: "c1", title: "New Chat", model: null, workspace: null, profileId: null, createdAt: "2026-12-25", updatedAt: "2026-12-25" };
    case "dictate_cancel":
    case "speak_stop":
    case "send_message":
      return null;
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

const { dictation, setDictationEnabled } = await import("./ui/dictation");
const { listenModels } = await import("./ui/listenModels");

it("sends what was said in a conversation, and leaves the message box alone", async () => {
  localStorage.setItem(ONBOARDED_KEY, "1");
  setDictationEnabled(true);
  render(
    <FeaturesProvider>
      <App />
    </FeaturesProvider>,
  );
  act(() => listenModels.set({ models: [{ kind: "words", name: "Words", done: 1, total: 1, ready: true }], running: false, bytesPerSec: 0, error: null, tellsApart: true }));
  const talk = await screen.findByRole("button", { name: "Talk with Pip" });
  await waitFor(() => expect((talk as HTMLButtonElement).disabled).toBe(false));
  fireEvent.change(screen.getByPlaceholderText(/Ask anything/), { target: { value: "Half a thought" } });
  await userEvent.setup().click(talk);
  expect(await screen.findByRole("dialog", { name: "Talk with Pip" })).toBeTruthy();
  await screen.findByText("I'm listening");
  expect(calls.find((c) => c.command === "dictate_start")?.args).toMatchObject({ handsFree: true });

  act(() => {
    dictation.ended({ id: 1, how: "text", text: "/goal is a word I said", note: null });
    dictation.set(null);
  });
  await waitFor(() => expect(calls.find((c) => c.command === "send_message")?.args).toMatchObject({ content: "/goal is a word I said", spoken: true }));
  // Still the same conversation, though the chat only got its id now.
  expect(screen.getByRole("dialog", { name: "Talk with Pip" })).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Type instead" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Talk with Pip" })).toBeNull());
  expect(screen.getByDisplayValue("Half a thought")).toBeTruthy();
  expect(calls.some((c) => c.command === "dictate_cancel" || c.command === "speak_stop")).toBe(true);
}, 30_000);
