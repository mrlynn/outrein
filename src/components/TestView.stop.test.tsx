import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ModelInfo, ProbeEvent, ProbeSession, ProbeSummary } from "../api";
import { TestView } from "./TestView";

const run = vi.hoisted(() => ({ send: (_: unknown) => {}, end: (_: unknown) => {} }));

vi.mock("../api", async (orig) => {
  const real = await orig<typeof import("../api")>();
  const quiet = new Proxy({} as Record<string, unknown>, {
    get: (made, name: string) => (made[name] ??= vi.fn(() => new Promise(() => {}))),
  });
  quiet.listProbes = vi.fn(async (): Promise<ProbeSummary[]> => [{ id: "instruct.exact", title: "Exact", category: "instruction_following", categoryLabel: "Instructions", blurb: "", source: "suite" }]);
  quiet.runProbes = vi.fn((_p: string[], _m: string[], onEvent: (e: ProbeEvent) => void) => {
    run.send = onEvent as (e: unknown) => void;
    return new Promise<ProbeSession | null>((resolve) => { run.end = resolve as (s: unknown) => void; });
  });
  return { ...real, api: quiet };
});

describe("Stop on the Test screen", () => {
  it("asks that run to stop, then is ready for the next one", async () => {
    const { api } = await import("../api");
    const models = [{ key: "ollama::fake", name: "fake" }] as unknown as ModelInfo[];
    render(<TestView models={models} active />);
    const start = await screen.findByRole("button", { name: "Run" });
    await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(start);
    act(() => run.send({ event: "started", data: { sessionId: "s", total: 1, jobId: "job-1" } }));
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(api.activityStop).toHaveBeenCalledWith("job-1");
    await act(async () => run.end(null));
    expect(screen.getByText("Stopped. Nothing was saved.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Run" }) as HTMLButtonElement).disabled).toBe(false);
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });
});
