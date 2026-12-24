import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ModelEntry, ModelTestRunning } from "../api";
import { ASSISTANTS, TESTS } from "../assistants-fixture";

const startModelTest = vi.fn(async () => {});
const stopModelTest = vi.fn(async () => {});
const dismissModelTest = vi.fn(async () => {});
const readTests = vi.fn(async () => TESTS);

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, modelTests: readTests, startModelTest, stopModelTest, dismissModelTest } };
});

const { modelTests } = await import("../ui/modelTests");
const { ModelChoice } = await import("./ModelChoice");
const { ModelTestCard } = await import("./ModelTestCard");

const wren = ASSISTANTS.find((a) => a.id === "wren")!;
const entry = (name: string) => ({ key: `ollama::${name}`, name, backendName: "Ollama", size: 5e9, fit: "fits" }) as ModelEntry;
const MODELS = ["qwen2.5:7b", "llama3.1:8b", "a", "b", "c", "d"].map(entry);
const RUNNING: ModelTestRunning = { model: "ollama::a", kit: "writing", kitTitle: "Writing and communication", job: "Cut an email to 80 words", done: 3, total: 12, passed: 2, secondsLeft: 700, stopping: false };

const show = async (who = wren) => {
  const on = { onPick: vi.fn(), onKit: vi.fn(), onFindModel: vi.fn() };
  render(<ModelChoice who={who} models={MODELS} {...on} />);
  await screen.findByText("Not tested yet");
  return on;
};

beforeEach(() => {
  vi.clearAllMocks();
  act(() => modelTests.set({ running: null, ended: null }));
});

describe("ModelChoice", () => {
  it("ranks the models by the assistant's kind of work", async () => {
    const { onPick } = await show();
    expect(screen.getByText("Tested on this Mac")).toBeTruthy();
    expect(screen.getByText("Best here")).toBeTruthy();
    expect(screen.getByText(/^Passed 9 of 12 jobs\. 38 tokens a second/)).toBeTruthy();
    await userEvent.click(screen.getByRole("radio", { name: /qwen2\.5:7b/ }));
    expect(onPick).toHaveBeenCalledWith("ollama::qwen2.5:7b");
  });

  it("says what the chosen one didn't manage", async () => {
    await show({ ...wren, model: "ollama::qwen2.5:7b" });
    expect(screen.getByText(/^Didn't manage: Apply a style guide;/)).toBeTruthy();
  });

  it("tests a model on that work, and goes further with a good one", async () => {
    await show();
    await userEvent.click(screen.getByRole("button", { name: "Test: a" }));
    expect(startModelTest).toHaveBeenLastCalledWith("ollama::a", "writing", 1);
    await userEvent.click(screen.getByRole("button", { name: "Test more: qwen2.5:7b" }));
    expect(startModelTest).toHaveBeenLastCalledWith("ollama::qwen2.5:7b", "writing", 3);
    expect(screen.queryByRole("button", { name: "Test more: llama3.1:8b" })).toBeNull();
  });

  it("keeps a long list short", async () => {
    await show();
    expect(screen.queryByTitle("d")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Show all 4" }));
    expect(screen.queryByTitle("d")).toBeTruthy();
  });

  it("always lists the one it uses", async () => {
    await show({ ...wren, model: "ollama::d" });
    expect(screen.queryByTitle("d")).toBeTruthy();
  });

  it("shows a test as it goes, and reads the result when it ends", async () => {
    await show();
    act(() => modelTests.set({ running: RUNNING, ended: null }));
    expect(screen.getByText("Cut an email to 80 words, 3 of 12 done, about 12 minutes left")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Test: b" }) as HTMLButtonElement).disabled).toBe(true);
    await userEvent.click(screen.getByRole("button", { name: "Stop testing a" }));
    expect(stopModelTest).toHaveBeenCalled();
    const before = readTests.mock.calls.length;
    await act(async () => modelTests.set({ running: null, ended: null }));
    expect(readTests.mock.calls.length).toBe(before + 1);
  });

  it("says why a test couldn't start", async () => {
    startModelTest.mockRejectedValueOnce("a is being tested now.");
    await show();
    await userEvent.click(screen.getByRole("button", { name: "Test: b" }));
    expect((await screen.findByRole("alert")).textContent).toBe("a is being tested now.");
  });
});

describe("ModelTestCard", () => {
  it("follows a test and says how it ended", async () => {
    render(<ModelTestCard />);
    expect(screen.queryByText(/Testing/)).toBeNull();
    act(() => modelTests.set({ running: RUNNING, ended: null }));
    expect(screen.getByText("Writing and communication, 3 of 12, about 12 minutes left")).toBeTruthy();
    const ended = { model: "ollama::a", kit: "writing", kitTitle: "Writing and communication", done: 12, total: 12, passed: 9, stopped: false, error: null };
    act(() => modelTests.set({ running: null, ended }));
    expect(screen.getByText("Writing and communication: passed 9 of 12 tries.")).toBeTruthy();
    act(() => modelTests.set({ running: null, ended: { ...ended, error: "Node isn't installed" } }));
    expect(screen.getByText("Node isn't installed")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(dismissModelTest).toHaveBeenCalled();
  });
});
