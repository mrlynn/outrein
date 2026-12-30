import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { LabExperiment, ModelEntry, ProbeSummary, Release } from "../api";
import { defaultVariant } from "../lab/logic";

const run = vi.hoisted(() => ({ send: (_: unknown) => {}, end: (_: unknown) => {} }));

vi.mock("../api", async (orig) => {
  const real = await orig<typeof import("../api")>();
  const quiet = new Proxy({} as Record<string, unknown>, {
    get: (made, name: string) => (made[name] ??= vi.fn(() => new Promise(() => {}))),
  });
  // The last argument of each is where its events go.
  const long = () =>
    vi.fn((...args: unknown[]) => {
      run.send = args[args.length - 1] as (e: unknown) => void;
      return new Promise((resolve) => { run.end = resolve; });
    });
  for (const name of ["runLab", "rerunLab", "startBakeoff", "pullModel"]) quiet[name] = long();
  return { ...real, api: quiet };
});

const models = [{ key: "ollama::one", name: "one" }, { key: "ollama::two", name: "two" }] as unknown as ModelEntry[];
const probe: ProbeSummary = { id: "latency.pong", title: "Pong", category: "tokens_per_sec", categoryLabel: "Speed", blurb: "", source: "suite" };
const enabled = (name: string) => !(screen.getByRole("button", { name }) as HTMLButtonElement).disabled;

async function pressStop(name = "Stop") {
  const { api } = await import("../api");
  act(() => run.send({ event: "started", data: { jobId: "job-1", total: 2, experimentId: "e", bakeoffId: "b" } }));
  fireEvent.click(screen.getByRole("button", { name }));
  expect(api.activityStop).toHaveBeenCalledWith("job-1");
}

beforeEach(async () => {
  const { api } = await import("../api");
  vi.mocked(api.activityStop).mockReset().mockResolvedValue(true);
});

describe("Stop on long work", () => {
  it("ends a Lab run and leaves the Lab ready for another", async () => {
    const { LabView } = await import("./LabView");
    render(<LabView models={models} profiles={[]} probes={[probe]} onOpenTraces={() => {}} />);
    await waitFor(() => expect(enabled("Run")).toBe(true));
    fireEvent.click(screen.getByRole("button", { name: "Run" }));
    await pressStop();
    await act(async () => run.end(null));
    expect(screen.getByText("Stopped. Nothing was saved.")).toBeTruthy();
    expect(enabled("Run")).toBe(true);
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });

  it("shows the earlier results again when a Lab rerun is stopped", async () => {
    const { api } = await import("../api");
    const saved = {
      id: "e", title: "Warmer", model: "ollama::one", modelDigest: null, dial: "temperature", differing: ["temperature"], confounded: false, repetitions: 1,
      variantA: defaultVariant(), variantB: { ...defaultVariant(), temperature: 0.9 }, probeIds: [probe.id], createdAt: "", updatedAt: "", trials: [], estimate: null, repro: {},
    } as unknown as LabExperiment;
    vi.mocked(api.listLabExperiments).mockResolvedValue([{ ...saved, trialCount: 2 }] as never);
    vi.mocked(api.getLabExperiment).mockResolvedValue(saved);
    const { LabView } = await import("./LabView");
    render(<LabView models={models} profiles={[]} probes={[probe]} onOpenTraces={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Rerun" }));
    await pressStop();
    await act(async () => run.end(null));
    expect(await screen.findByText("Stopped. The earlier results are kept.")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Warmer" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });

  it("ends a bake-off and leaves it ready for another", async () => {
    const { BakeoffView } = await import("./BakeoffView");
    render(<BakeoffView models={models} workspace="/tmp/w" profile={null} useTools onChooseWorkspace={() => {}} />);
    fireEvent.change(screen.getByLabelText("Task"), { target: { value: "say pong" } });
    for (const box of screen.getAllByRole("checkbox")) fireEvent.click(box);
    fireEvent.click(screen.getByRole("button", { name: "Run bake-off" }));
    await pressStop();
    await act(async () => run.end(null));
    expect(screen.getByText("Stopped. No bake-off was saved.")).toBeTruthy();
    expect(enabled("Run bake-off")).toBe(true);
  });

  it("ends a pull from the release list, without an error", async () => {
    const { ReleaseList } = await import("../discover/ReleaseList");
    const release: Release = {
      id: "ollama:qwen9", repo: "ollama/qwen9", publisher: "Ollama library", name: "qwen9", releasedAt: "2026-12-19T00:00:00Z", kinds: [], parameterLabel: null,
      estimateBytes: null, fit: null, downloads: null, likes: null, trending: false, community: false, license: null, source: "ollama", summary: null, pullName: "qwen9",
      sizes: ["8b"], url: "https://ollama.com/library/qwen9", flags: [], formats: [], formatsChecked: true, tooBig: false, featured: false, score: 0, vetting: null,
    };
    const feed = { releases: [release], fetchedAt: release.releasedAt, fromCache: false, failed: [], detectedVramGb: 24, vetBudgetGb: 24, vetBudgetTypical: false };
    render(<ReleaseList feed={feed} error={null} loading={false} since={0} onOpen={() => {}} onRefresh={() => {}} now={Date.parse("2026-12-20")} />);
    fireEvent.click(screen.getByRole("button", { name: /Show qwen9/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Pull 8b" }));
    await pressStop();
    await act(async () => run.end(false));
    expect(enabled("Pull 8b")).toBe(true);
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("ends the pull of a quick check, which can then start again", async () => {
    const { QuickCheck } = await import("../discover/QuickCheck");
    const { api } = await import("../api");
    render(<QuickCheck pullName="qwen9:8b" />);
    fireEvent.click(screen.getByRole("button", { name: /Pull and check/ }));
    await pressStop();
    await act(async () => run.end(false));
    expect(screen.getByRole("button", { name: /Pull and check/ })).toBeTruthy();
    expect(api.runProbes).not.toHaveBeenCalled();
  });
});
