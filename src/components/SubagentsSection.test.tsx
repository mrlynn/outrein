import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { TraceStep } from "../api";
import { laneOf } from "../runLanes";
import { SUBAGENT_ASK, SUBAGENT_ASK_ID, SUBAGENT_CHAT, SUBAGENT_SETTINGS, SUBAGENT_STEP_INDEX, SUBAGENT_TRACE_STEPS } from "../subagent/fixture";

afterEach(() => cleanup());

const saveSubagents = vi.fn();
const setSubagentsEnabled = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getSubagentSettings: () => Promise.resolve(SUBAGENT_SETTINGS),
      saveSubagents: (...args: unknown[]) => saveSubagents(...args),
      setSubagentsEnabled: (...args: unknown[]) => setSubagentsEnabled(...args),
    },
  };
});

const { SubagentsSection, modelChoice, toolSummary } = await import("./SubagentsSection");
const { RunDebugger } = await import("./RunDebugger");
const { MessageList } = await import("./MessageList");

describe("Subagent settings", () => {
  it("edits an agent's tools and model, adds one, and saves the list", async () => {
    const user = userEvent.setup();
    saveSubagents.mockImplementation((agents: unknown) => Promise.resolve(agents));
    setSubagentsEnabled.mockResolvedValue(undefined);
    render(<SubagentsSection />);
    const explorer = await screen.findByRole("group", { name: "Tools for explorer" });
    expect(within(explorer).getByRole("button", { name: "read_file" }).getAttribute("aria-pressed")).toBe("true");
    await user.click(within(explorer).getByRole("button", { name: "run_shell" }));

    await user.click(screen.getByRole("button", { name: "Add subagent" }));
    expect(screen.getByRole("group", { name: "Tools for helper-3" })).toBeTruthy();

    await user.click(screen.getByLabelText("Offer the delegate tool"));
    expect(setSubagentsEnabled).toHaveBeenCalledWith(false);

    await user.click(screen.getByRole("button", { name: "Save subagents" }));
    const saved = saveSubagents.mock.calls[0]?.[0] as { name: string; tools: string[] }[];
    expect(saved.map((a) => a.name)).toEqual(["explorer", "worker", "helper-3"]);
    expect(saved[0]?.tools).toContain("run_shell");
    expect(await screen.findByText("Saved. New turns use these.")).toBeTruthy();
  });

  it("names model choices and tool lists plainly", () => {
    expect(modelChoice("")).toBe("");
    expect(modelChoice("fast")).toBe("fast");
    expect(modelChoice("ollama::qwen3:4b")).toBe("custom");
    expect(toolSummary([])).toBe("every tool the main agent has");
    expect(toolSummary(["grep", "read_file"])).toBe("read-only: grep, read_file");
    expect(toolSummary(["read_file", "write_file"])).toBe("read_file, write_file");
  });
});

describe("Subagents in Runs", () => {
  it("gets its own lane and opens its nested run", () => {
    expect(laneOf("subagent")).toBe("subagent");
    render(<RunDebugger steps={SUBAGENT_TRACE_STEPS} replayable={false} initialStep={SUBAGENT_STEP_INDEX} />);
    const nested = screen.getByRole("region", { name: "Subagent run debugger" });
    expect(within(nested).getByRole("button", { name: "Model turn 1" })).toBeTruthy();
    expect(screen.getByText(/3 model steps · 3 tool results/)).toBeTruthy();
    // The nested run is not offered for replay and does not claim it cannot be.
    expect(within(nested).queryByText(/cannot be replayed/)).toBeNull();
  });

  it("does not draw a nested run for an ordinary step", () => {
    const plain: TraceStep[] = SUBAGENT_TRACE_STEPS.filter((step) => step.kind !== "subagent");
    render(<RunDebugger steps={plain} replayable={false} />);
    expect(screen.queryByRole("region", { name: "Subagent run debugger" })).toBeNull();
  });
});

describe("Subagent approvals in the chat", () => {
  it("shows the subagent's call, names the agent, and answers for that call", async () => {
    const user = userEvent.setup();
    const onDecide = vi.fn();
    render(
      <MessageList
        messages={SUBAGENT_CHAT}
        streamingText=""
        streamingModel="ollama::m"
        awaiting={new Set([SUBAGENT_ASK_ID])}
        approvalHints={{ [SUBAGENT_ASK_ID]: { subagent: SUBAGENT_ASK } }}
        notices={[]}
        onDecide={onDecide}
      />,
    );
    expect(screen.getByText("Subagent worker asks to run a tool")).toBeTruthy();
    const card = screen.getByLabelText("Subagent worker asks to run search_replace");
    await user.click(within(card).getAllByRole("button", { name: /^Allow/ })[0]!);
    expect(onDecide).toHaveBeenCalledWith(SUBAGENT_ASK_ID, expect.anything());
  });
});
