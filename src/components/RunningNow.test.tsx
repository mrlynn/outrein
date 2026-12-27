import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type Job } from "../api";
import { RunningBadge, RunningNow } from "./RunningNow";
import { activity, howFar, howLong, label } from "../ui/activity";
import { RUNNING_JOBS, RUNNING_LOADED } from "../ui/activityFixture";

const status = { modelCount: 2, reachable: ["Ollama"], unreachable: ["LM Studio"], loading: false };

function open(jobs: Job[], loaded = RUNNING_LOADED) {
  activity.set({ jobs, loaded });
  const did = { onClose: vi.fn(), onOpen: vi.fn(), onOpenModels: vi.fn(), onOpenActivity: vi.fn() };
  render(<RunningNow open status={status} {...did} />);
  return did;
}
const row = (title: string) => screen.getByText(title).closest("li")!;

afterEach(() => {
  act(() => activity.set({ jobs: [], loaded: [] }));
  vi.restoreAllMocks();
});

describe("Running now", () => {
  it("lists each job with what it is on, how far it is and where it runs", () => {
    open(RUNNING_JOBS);
    const kit = within(row("Job kit: Writing and communication"));
    expect(kit.getByText("Shorten a long update")).toBeTruthy();
    expect(kit.getByText("12 of 36")).toBeTruthy();
    expect(kit.getByText("qwen3.5:9b · 18 min · from Terminal")).toBeTruthy();
    expect(screen.getByText("5.2 GB of 12.1 GB")).toBeTruthy();
    expect(screen.getByText("Waiting for you: Run npm test")).toBeTruthy();
    expect(screen.getByText("In memory: qwen4:latest, 24.1 GB")).toBeTruthy();
    expect(screen.getByText("Ollama connected, LM Studio not reachable")).toBeTruthy();
  });

  it("goes to the work, and offers no page where there is none", async () => {
    const did = open(RUNNING_JOBS);
    expect(within(row("Job kit: Writing and communication")).queryByRole("button", { name: /Shorten/ })).toBeNull();
    await userEvent.click(screen.getByText("Ratchet on Garden"));
    expect(did.onClose).toHaveBeenCalled();
    expect(did.onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: "ratchet" }));
  });

  it("stops a job and shows it stopping", async () => {
    open(RUNNING_JOBS);
    const stop = vi.spyOn(api, "activityStop").mockResolvedValue(true);
    vi.spyOn(api, "activityNow").mockResolvedValue({
      jobs: RUNNING_JOBS.map((j) => (j.id === "k1" ? { ...j, state: "stopping" as const } : j)),
      loaded: [],
    });
    await userEvent.click(screen.getByRole("button", { name: "Stop Job kit: Writing and communication" }));
    expect(stop).toHaveBeenCalledWith("k1");
    await waitFor(() => expect(screen.getByText("Stopping…")).toBeTruthy());
    expect(screen.getByRole("button", { name: "Stop Job kit: Writing and communication" })).toHaveProperty("disabled", true);
    expect(screen.queryByRole("button", { name: "Stop Answering in Reading list" })).toBeNull();
  });

  it("says why a job couldn't be stopped", async () => {
    open(RUNNING_JOBS);
    vi.spyOn(api, "activityStop").mockRejectedValue(new Error("disk full"));
    await userEvent.click(screen.getByRole("button", { name: "Stop gpt-oss 20B" }));
    expect((await screen.findByRole("alert")).textContent).toBe("Couldn't stop gpt-oss 20B: disk full");
  });

  it("says when nothing is running", () => {
    open([], []);
    expect(screen.getByText("Nothing is running.")).toBeTruthy();
  });

  it("links to Activity from See all in Activity", async () => {
    const did = open(RUNNING_JOBS);
    const link = screen.getByRole("button", { name: "See all in Activity" });
    expect(link).toBeTruthy();
    await userEvent.click(link);
    expect(did.onClose).toHaveBeenCalled();
    expect(did.onOpenActivity).toHaveBeenCalledTimes(1);
  });

  it("still offers See all in Activity when the list is empty", async () => {
    const did = open([], []);
    await userEvent.click(screen.getByRole("button", { name: "See all in Activity" }));
    expect(did.onClose).toHaveBeenCalled();
    expect(did.onOpenActivity).toHaveBeenCalledTimes(1);
  });

  it("sums it up for the status line", () => {
    const [chat, ratchet, , download] = RUNNING_JOBS;
    expect(label([])).toBe("");
    expect(label(RUNNING_JOBS)).toBe("1 waiting for you");
    expect(label([ratchet])).toBe("Ratchet on Garden");
    expect(label([download])).toBe("Downloading gpt-oss 20B");
    expect(label([ratchet, download])).toBe("2 running");
    expect(howFar(chat)).toBe("");
    expect(howLong(0, 59_000)).toBe("Just started");
    expect(howLong(0, 125 * 60_000)).toBe("2 h 5 min");
  });

  it("shows a count while the sidebar is hidden", async () => {
    const onOpen = vi.fn();
    const { rerender } = render(<RunningBadge count={3} onOpen={onOpen} />);
    await userEvent.click(screen.getByRole("button", { name: /^3 running/ }));
    expect(onOpen).toHaveBeenCalled();
    rerender(<RunningBadge count={0} onOpen={onOpen} />);
    expect(screen.queryByRole("button")).toBeNull();
  });
});
