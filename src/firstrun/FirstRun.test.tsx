import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { EngineDownloadEvent, FirstRunPlan, FoundServer, GgufRequest, QuickEvent } from "../api";
import { listenModels } from "../ui/listenModels";
import { engineDownload, startEngineDownload } from "../ui/engineDownload";
import { FirstRun, type FirstRunApi } from "./FirstRun";
import { FOUND } from "./preview";
import { coming, HERE, MISSING, SOURCES } from "../listen.fixture";

const GB = 1024 ** 3;

const PLAN: FirstRunPlan = {
  chip: "Apple M2",
  memoryBytes: 16 * GB,
  freeBytes: 180 * GB,
  unifiedMemory: true,
  pick: {
    name: "qwen3.5:9b",
    label: "Qwen3.5 9B",
    sizeBytes: 5.3 * GB,
    why: "Your Mac has 16 GB of unified memory, so this model runs well and leaves room for your other apps.",
    gguf: { name: "Qwen3.5-9B-Q4_K_M", repo: "unsloth/Qwen3.5-9B-GGUF", files: ["Qwen3.5-9B-Q4_K_M.gguf"], sizeBytes: 5.3 * GB },
    noRoom: false,
  },
  others: [
    {
      name: "qwen3.5:4b",
      label: "Qwen3.5 4B",
      sizeBytes: 2.6 * GB,
      why: "A lighter fit.",
      gguf: { name: "Qwen3.5-4B-Q4_K_M", repo: "unsloth/Qwen3.5-4B-GGUF", files: ["Qwen3.5-4B-Q4_K_M.gguf"], sizeBytes: 2.6 * GB },
      noRoom: false,
    },
  ],
  reason: "Your Mac has 16 GB of unified memory, so this model runs well and leaves room for your other apps.",
};

function setup(over: Partial<FirstRunApi> = {}, props: Partial<React.ComponentProps<typeof FirstRun>> = {}) {
  const io = {
    engineStatus: vi.fn(async () => ({ available: true }) as Awaited<ReturnType<FirstRunApi["engineStatus"]>>),
    machineFacts: vi.fn(async () => ({ chip: "Apple M2", memoryBytes: 16 * GB, osVersion: "macOS 26", freeBytes: 180 * GB })),
    firstRunPlan: vi.fn(async () => PLAN),
    detectLocalServers: vi.fn(async () => [] as FoundServer[]),
    scanLocalModels: vi.fn(async () => ({ models: [], folders: FOUND.folders })),
    adoptLocalModel: vi.fn(async () => "qwen3-8b"),
    engineDownload: vi.fn(async () => "Qwen3.5-9B-Q4_K_M"),
    engineCancelDownload: vi.fn(async () => {}),
    enginePartialBytes: vi.fn(async () => 0),
    engineRestart: vi.fn(async () => {}),
    quickAsk: vi.fn(async (_id: string, _model: string, _m: unknown, onEvent: (e: QuickEvent) => void) => {
      onEvent({ event: "delta", data: { text: "Hi" } });
      onEvent({ event: "done" });
    }),
    cancelQuickAsk: vi.fn(async () => {}),
    listenSources: vi.fn(async () => ({ ...SOURCES, models: MISSING })),
    listenGetModels: vi.fn(async () => {}),
    listenStopModels: vi.fn(async () => {}),
    ...over,
  } satisfies FirstRunApi;
  const on = { onRefresh: vi.fn(), onUseModel: vi.fn(), onStart: vi.fn(), onBrowse: vi.fn(), onOpenSettings: vi.fn() };
  render(<FirstRun models={[]} loading={false} reachable={[]} io={io} {...on} {...props} />);
  return { io, ...on };
}
const click = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));

function heldDownload() {
  const held = { send: (_: EngineDownloadEvent) => {}, finish: (_: string) => {}, fail: (_: unknown) => {} };
  const engineDownload = vi.fn(
    (_r: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) =>
      new Promise<string>((resolve, reject) => {
        held.send = onEvent;
        held.finish = resolve;
        held.fail = reject;
      }),
  );
  return { held, engineDownload };
}

afterEach(() => {
  cleanup();
  listenModels.set(null);
  engineDownload.reset();
});

describe("FirstRun", () => {
  it("recommends one model with a plain reason, and can choose another", async () => {
    setup();
    expect(await screen.findByRole("radio", { name: /Qwen3.5 9B/ })).toBeTruthy();
    expect(screen.getAllByText(/16 GB of unified memory/).length).toBeGreaterThan(0);
    await click("Choose another");
    expect(await screen.findByText("Qwen3.5 4B")).toBeTruthy();
  });

  it("offers what you already have as an equal first choice", async () => {
    setup({
      detectLocalServers: vi.fn(async () => [{ id: "ollama", name: "Ollama", url: "http://127.0.0.1:11434", models: ["llama3.2:3b"] }]),
      scanLocalModels: vi.fn(async () => FOUND),
    });
    expect(await screen.findByRole("radio", { name: /Use what you already have/ })).toBeTruthy();
    expect(screen.getByRole("radio", { name: /Download Qwen3.5 9B/ })).toBeTruthy();
  });

  it("downloads the recommended model, shows honest progress, and can keep exploring", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ engineDownload: fetch });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    await click("Download Qwen3.5 9B");
    held.send({ event: "progress", data: { file: "f", done: 2 * GB, total: 4 * GB, bytesPerSec: 100_000_000 } });
    expect((await screen.findByRole("progressbar", { name: "Getting Qwen3.5 9B" })).getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText(/2\.0 GB of 4\.0 GB · 100 MB\/s · about 1 min left|under a minute left/)).toBeTruthy();
    await click("Keep exploring");
    expect(t.onStart).toHaveBeenCalledWith(null);
    expect(t.io.engineCancelDownload).not.toHaveBeenCalled();
    held.finish("Qwen3.5-9B-Q4_K_M");
    await waitFor(() => expect(t.onUseModel).toHaveBeenCalledWith("engine::Qwen3.5-9B-Q4_K_M"));
  });

  it("pauses and resumes a download", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ engineDownload: fetch });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    await click("Download Qwen3.5 9B");
    expect(await screen.findByRole("button", { name: "Pause" })).toBeTruthy();
    t.io.engineCancelDownload.mockImplementation(async () => held.fail("Download stopped. Start it again to pick up where it left off."));
    await click("Pause");
    expect(await screen.findByRole("heading", { name: "Paused." })).toBeTruthy();
    await click("Resume");
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
  });

  it("shows a kind message when there is no network", async () => {
    setup({ engineDownload: vi.fn(() => Promise.reject("Could not reach Hugging Face: dns error")) });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    await click("Download Qwen3.5 9B");
    expect(await screen.findByRole("heading", { name: "No network" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Connect to the internet/ })).toBeTruthy();
  });

  it("shows a kind message when the disk is full", async () => {
    setup({
      firstRunPlan: vi.fn(async () => ({ ...PLAN, pick: { ...PLAN.pick!, noRoom: true }, freeBytes: GB })),
      machineFacts: vi.fn(async () => ({ chip: "Apple M2", memoryBytes: 16 * GB, osVersion: "macOS 26", freeBytes: GB })),
    });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    await click("Download Qwen3.5 9B");
    expect(await screen.findByText("Not enough free disk")).toBeTruthy();
  });

  it("shows a kind message when the engine didn't start", async () => {
    setup({
      engineStatus: vi.fn(async () => ({ available: false, problem: "The engine failed to start" }) as Awaited<ReturnType<FirstRunApi["engineStatus"]>>),
    });
    await screen.findByText(/The built-in engine didn't start/);
    await click("Download Qwen3.5 9B");
    expect(await screen.findByRole("heading", { name: "The built-in engine didn't start" })).toBeTruthy();
  });

  it("uses a model that was already here", async () => {
    const t = setup({
      scanLocalModels: vi.fn(async () => FOUND),
      detectLocalServers: vi.fn(async () => [{ id: "ollama", name: "Ollama", url: "", models: ["qwen3-coder:30b"] }]),
    });
    await screen.findByRole("radio", { name: /Use what you already have/ });
    await userEvent.click(screen.getByRole("radio", { name: /Use what you already have/ }));
    await waitFor(() => expect(t.io.adoptLocalModel).toHaveBeenCalled());
    await waitFor(() => expect(t.onStart).toHaveBeenCalled());
  });
});

describe("meetings", () => {
  const question = "Shall I sit in on your meetings?";

  it("asks, gets both models after a yes, and follows them", async () => {
    const t = setup();
    await screen.findByText(question);
    expect(t.io.listenGetModels).not.toHaveBeenCalled();
    await click("Yes, get ready");
    expect(t.io.listenGetModels).toHaveBeenCalledOnce();
    expect(screen.queryByText(question)).toBeNull();
    act(() => listenModels.set(coming(500e6)));
    expect(await screen.findByText("Downloading the models for meetings")).toBeTruthy();
    act(() => listenModels.set(HERE));
    expect(await screen.findByText("I can sit in on your meetings")).toBeTruthy();
  });

  it("downloads nothing after a no", async () => {
    const t = setup();
    await screen.findByText(question);
    await click("Not now");
    expect(screen.queryByText(question)).toBeNull();
    expect(t.io.listenGetModels).not.toHaveBeenCalled();
  });

  it("doesn't ask where it can't listen, or when the models are here", async () => {
    setup({ listenSources: vi.fn(async () => ({ ...SOURCES, models: MISSING, problem: "Needs macOS 14.4" })) });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    expect(screen.queryByText(question)).toBeNull();
    cleanup();
    setup({ listenSources: vi.fn(async () => SOURCES) });
    await screen.findByRole("radio", { name: /Qwen3.5 9B/ });
    expect(screen.queryByText(question)).toBeNull();
  });
});

describe("starting by itself", () => {
  const ready = () => screen.findByRole("radio", { name: /Qwen3.5 9B/ });

  it("gets the recommended model on a Mac with none, without leaving the first screen", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ engineDownload: fetch }, { autoStart: true });
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(1));
    expect(fetch.mock.calls[0][0]).toMatchObject({ name: "Qwen3.5-9B-Q4_K_M" });
    expect(screen.getByRole("heading", { name: "Let's get you chatting." })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose another" })).toBeTruthy();
    held.finish("Qwen3.5-9B-Q4_K_M");
    await waitFor(() => expect(t.onUseModel).toHaveBeenCalledWith("engine::Qwen3.5-9B-Q4_K_M"));
    await waitFor(() => expect(t.onStart).toHaveBeenCalledWith(null));
  });

  it("can be paused, and picked up again", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ engineDownload: fetch }, { autoStart: true });
    t.io.engineCancelDownload.mockImplementation(async () => held.fail("Download stopped. Start it again to pick up where it left off."));
    await userEvent.click(await screen.findByRole("button", { name: "Pause" }));
    await userEvent.click(await screen.findByRole("button", { name: "Resume Qwen3.5 9B" }));
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
  });

  it("changes to another model once the first download has let go", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ engineDownload: fetch }, { autoStart: true });
    t.io.engineCancelDownload.mockImplementation(async () => {
      const stop = held.fail;
      setTimeout(() => stop("Download stopped. Start it again to pick up where it left off."), 20);
    });
    await screen.findByRole("button", { name: "Pause" });
    await click("Choose another");
    await userEvent.click(screen.getByRole("radio", { name: /Qwen3.5 4B/ }));
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
    expect(fetch.mock.calls[1][0]).toMatchObject({ name: "Qwen3.5-4B-Q4_K_M" });
    expect(await screen.findByRole("progressbar", { name: "Getting Qwen3.5 4B" })).toBeTruthy();
  });

  it.each<[string, Partial<FirstRunApi>, Partial<React.ComponentProps<typeof FirstRun>>]>([
    ["when it wasn't asked to", {}, { autoStart: false }],
    ["when this Mac already has a model", { scanLocalModels: vi.fn(async () => FOUND) }, {}],
    ["when a server has one", { detectLocalServers: vi.fn(async () => [{ id: "ollama", name: "Ollama", url: "", models: ["llama3.2:3b"] }]) }, {}],
    ["when looking around this Mac failed", { scanLocalModels: vi.fn(() => Promise.reject("no")) }, {}],
    ["when the disk is too full", { firstRunPlan: vi.fn(async () => ({ ...PLAN, pick: { ...PLAN.pick!, noRoom: true } })) }, {}],
    ["when an earlier try left something", { enginePartialBytes: vi.fn(async () => GB) }, {}],
    ["without the engine", { engineStatus: vi.fn(async () => ({ available: false, problem: "no" }) as Awaited<ReturnType<FirstRunApi["engineStatus"]>>) }, {}],
  ])("waits %s", async (_why, over, props) => {
    const t = setup(over, { autoStart: true, ...props });
    await ready();
    await waitFor(() => expect(t.io.enginePartialBytes).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 30));
    expect(t.io.engineDownload).not.toHaveBeenCalled();
  });
});

describe("startEngineDownload", () => {
  it("refuses a second download and clears up after a failure", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const job = startEngineDownload({ name: "a", repo: "o/a", files: ["a.gguf"] }, "A", fetch);
    await expect(startEngineDownload({ name: "b", repo: "o/b", files: ["b.gguf"] }, "B", fetch)).rejects.toThrow("A is still downloading");
    held.fail("Download stopped.");
    await expect(job).rejects.toBe("Download stopped.");
    expect(engineDownload.get()).toBeNull();
  });
});
