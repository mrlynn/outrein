import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TESTS } from "../assistants-fixture";

const startModelTest = vi.fn(async () => {});
const stopModelTest = vi.fn(async () => {});
const readTests = vi.fn(async () => TESTS);

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, modelTests: readTests, startModelTest, stopModelTest } };
});

const { modelTests } = await import("../ui/modelTests");
const { JobScores } = await import("./JobScores");

beforeEach(() => {
  vi.clearAllMocks();
  act(() => modelTests.set({ running: null, ended: null }));
});

describe("JobScores", () => {
  it("shows our scores before a download, with where they come from", async () => {
    render(<JobScores name="hf:unsloth/Qwen3.5-9B-GGUF" localKey={null} />);
    const row = screen.getByRole("button", { name: /^Engineering: passed 8 of 12 jobs every time, 3 more on some tries, 47s a job/ });
    expect(screen.getByText(/qwen3.5:9b in Ollama.*three tries.*M4 Pro/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Test it here/ })).toBeNull();
    expect(readTests).not.toHaveBeenCalled();
    await userEvent.click(row);
    expect(screen.getByText("Rename a function across a project")).toBeTruthy();
    expect(row.getAttribute("aria-expanded")).toBe("true");
  });

  it("says so when nobody has tested a model", () => {
    render(<JobScores name="hf:someone/New-Model-GGUF" localKey={null} />);
    expect(screen.getByText(/Nobody has tested this one yet/)).toBeTruthy();
  });

  it("tests a model that is on this Mac, one kit at a time", async () => {
    render(<JobScores name="ollama::qwen2.5:7b" localKey="ollama::qwen2.5:7b" />);
    expect(await screen.findByRole("button", { name: /^Writing and communication: passed 9 of 12 jobs on one try.*tested on this Mac/ })).toBeTruthy();
    expect(screen.queryByText(/Our scores/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Test it here: Video work" }));
    expect(startModelTest).toHaveBeenCalledWith("ollama::qwen2.5:7b", "video", 1);
    act(() =>
      modelTests.set({
        running: { model: "ollama::qwen2.5:7b", kit: "video", kitTitle: "Video work", job: "Order a shooting day", done: 3, total: 12, passed: 2, secondsLeft: 300, stopping: false },
        ended: null,
      }),
    );
    expect(screen.getByText("Order a shooting day, 3 of 12 done, about 5 minutes left")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Test it here: Science and data" })).toHaveProperty("disabled", true);
    await userEvent.click(screen.getByRole("button", { name: "Stop testing Video work" }));
    expect(stopModelTest).toHaveBeenCalled();
  });
});
