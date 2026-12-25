import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AssistantJob, AssistantPlan } from "../api";
import { MAILY, MAILY_PLAN } from "../assistants-fixture";

const assistantPlan = vi.fn<() => Promise<AssistantPlan>>();
const saveAssistantJob = vi.fn(async (job: AssistantJob) => job);
const runAssistantJob = vi.fn(async () => MAILY_PLAN.runs[0]);
const undoAssistantRun = vi.fn(async () => MAILY_PLAN.runs[0]);

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, assistantPlan, saveAssistantJob, runAssistantJob, undoAssistantRun } };
});

const { AssistantSchedule, whenLabel } = await import("./AssistantSchedule");
const EMPTY: AssistantPlan = { jobs: [], runs: [], gmail: "off" };

beforeEach(() => vi.clearAllMocks());

describe("AssistantSchedule", () => {
  it("gives an assistant the inbox, with a time, and says to connect Gmail", async () => {
    assistantPlan.mockResolvedValue(EMPTY);
    const onConnect = vi.fn();
    render(<AssistantSchedule who={MAILY} model="ollama::qwen3:8b" onConnect={onConnect} />);
    await userEvent.click(await screen.findByRole("button", { name: "Clear my inbox" }));
    expect((screen.getByLabelText("What counts as clutter?") as HTMLTextAreaElement).value).toMatch(/newsletters/);
    await userEvent.click(screen.getByRole("button", { name: "Connect apps" }));
    expect(onConnect).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Sun" }));
    await userEvent.click(screen.getByRole("button", { name: "Add a time" }));
    await userEvent.click(screen.getByRole("button", { name: "Save schedule" }));
    expect(saveAssistantJob).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "inbox", profileId: "maily", days: [1, 2, 3, 4, 5, 6], times: ["07:00", "17:00"], model: "ollama::qwen3:8b", on: true }),
    );
  });

  it("shows what a run cleared, and puts back one or all of it", async () => {
    assistantPlan.mockResolvedValue(MAILY_PLAN);
    render(<AssistantSchedule who={MAILY} model="ollama::qwen3:8b" />);
    expect(await screen.findByText(/^Every day at 0?7:00.* and (0?5|17):00/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: /cleared 4/ }));
    const emails = within(screen.getByRole("list", { name: "Emails" }));
    expect(emails.getByText("Back in the inbox")).toBeTruthy();
    await userEvent.click(emails.getByRole("button", { name: "Put back You have been selected" }));
    expect(undoAssistantRun).toHaveBeenLastCalledWith("r3", "t4");
    await waitFor(() => expect((screen.getByRole("button", { name: "Undo" }) as HTMLButtonElement).disabled).toBe(false));
    await userEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(undoAssistantRun).toHaveBeenLastCalledWith("r3", null);
    await userEvent.click(screen.getByRole("button", { name: "Try without moving anything" }));
    expect(runAssistantJob).toHaveBeenCalledWith("inbox", true);
  });

  it("says when in words", () => {
    expect(whenLabel({ days: [1, 2, 3, 4, 5], times: ["09:00"] })).toMatch(/^Weekdays at 0?9:00/);
  });
});
