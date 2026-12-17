import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi, beforeEach } from "vitest";
import type { ModelEntry, QuickEvent, QuickMessage } from "../api";

const quickAsk = vi.fn();
const cancelQuickAsk = vi.fn(async () => {});
const quickAskToChat = vi.fn(async () => "c1");
const setQuickAsk = vi.fn();
const hideQuickAsk = vi.fn(async () => {});

function model(name: string): ModelEntry {
  return {
    key: `ollama::${name}`,
    name,
    backendId: "ollama",
    backendName: "Ollama",
    size: 0,
    parameterSize: "4B",
    quantization: null,
    loaded: false,
    sizeVram: null,
    expiresAt: null,
    fit: null,
    family: null,
  };
}

const settings = {
  enabled: true,
  shortcut: "Alt+Space",
  model: "ollama::qwen3:4b",
  menuBar: true,
  menuIcon: "pip",
  shortcutLabel: "⌥Space",
  shortcutError: null,
  shortcuts: [["Alt+Space", "⌥Space"]] as [string, string][],
};

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      listModels: async () => ({ models: [model("qwen3:8b"), model("qwen3:4b")], unreachable: [] }),
      getQuickAsk: async () => settings,
      setQuickAsk: (...a: unknown[]) => setQuickAsk(...a),
      quickAsk: (...a: unknown[]) => quickAsk(...a),
      cancelQuickAsk: (id: string) => cancelQuickAsk(id),
      quickAskToChat: (m: string, ms: QuickMessage[]) => quickAskToChat(m, ms),
      hideQuickAsk: () => hideQuickAsk(),
    },
  };
});

const { QuickAsk, pickModel } = await import("./QuickAsk");

beforeEach(() => {
  vi.clearAllMocks();
  setQuickAsk.mockResolvedValue(settings);
});

describe("Quick Ask", () => {
  it("uses the saved model while it is installed, else the first", () => {
    const models = [model("a"), model("b")];
    expect(pickModel("ollama::b", models)).toBe("ollama::b");
    expect(pickModel("ollama::gone", models)).toBe("ollama::a");
    expect(pickModel("", [])).toBe("");
  });

  it("streams an answer, then moves the exchange into a chat", async () => {
    const user = userEvent.setup();
    let send: (e: QuickEvent) => void = () => {};
    let finish: () => void = () => {};
    quickAsk.mockImplementation(
      (_id: string, _model: string, _ms: QuickMessage[], onEvent: (e: QuickEvent) => void) =>
        new Promise<void>((resolve) => {
          send = onEvent;
          finish = resolve;
        }),
    );
    render(<QuickAsk embedded />);
    expect(await screen.findByRole("button", { name: "Model: qwen3:4b" })).toBeTruthy();

    await user.type(screen.getByRole("textbox", { name: "Question" }), "Capital of France?");
    expect(document.querySelector(".engraved-listening")).toBeTruthy();
    await user.keyboard("{Enter}");
    expect(screen.getByLabelText("Answering").classList.contains("engraved-thinking")).toBe(true);
    expect(quickAsk).toHaveBeenCalledWith(expect.any(String), "ollama::qwen3:4b", [{ role: "user", content: "Capital of France?" }], expect.any(Function));
    act(() => send({ event: "delta", data: { text: "Paris" } }));
    expect(await screen.findByText("Paris")).toBeTruthy();
    expect(screen.getByLabelText("Answering").classList.contains("engraved-working")).toBe(true);
    await act(async () => {
      send({ event: "done" });
      finish();
    });
    await waitFor(() => expect(screen.getByPlaceholderText("Ask a follow-up")).toBeTruthy());

    await user.keyboard("{Meta>}{Enter}{/Meta}");
    expect(quickAskToChat).toHaveBeenCalledWith("ollama::qwen3:4b", [
      { role: "user", content: "Capital of France?" },
      { role: "assistant", content: "Paris" },
    ]);
    await waitFor(() => expect(screen.getByPlaceholderText("Ask anything")).toBeTruthy());
  });

  it("stops on Esc while answering, and shows errors", async () => {
    const user = userEvent.setup();
    let send: (e: QuickEvent) => void = () => {};
    let finish: () => void = () => {};
    quickAsk.mockImplementation(
      (_id: string, _m: string, _ms: QuickMessage[], onEvent: (e: QuickEvent) => void) =>
        new Promise<void>((resolve) => {
          send = onEvent;
          finish = resolve;
        }),
    );
    render(<QuickAsk embedded />);
    await screen.findByRole("button", { name: "Model: qwen3:4b" });
    await user.type(screen.getByRole("textbox", { name: "Question" }), "hi{Enter}");
    await user.keyboard("{Escape}");
    expect(cancelQuickAsk).toHaveBeenCalledWith(quickAsk.mock.calls[0][0]);
    expect(hideQuickAsk).not.toHaveBeenCalled();
    await act(async () => {
      send({ event: "error", data: { message: "model not found" } });
      finish();
    });
    expect((await screen.findByRole("alert")).textContent).toContain("model not found");
  });

  it("saves the model picked in the panel", async () => {
    const user = userEvent.setup();
    render(<QuickAsk embedded />);
    await user.click(await screen.findByRole("button", { name: "Model: qwen3:4b" }));
    await user.click(screen.getByRole("menuitem", { name: /qwen3:8b/ }));
    await waitFor(() =>
      expect(setQuickAsk).toHaveBeenCalledWith({ enabled: true, shortcut: "Alt+Space", menuBar: true, menuIcon: "pip", model: "ollama::qwen3:8b" }),
    );
    expect(screen.getByRole("button", { name: "Model: qwen3:8b" })).toBeTruthy();
  });
});
