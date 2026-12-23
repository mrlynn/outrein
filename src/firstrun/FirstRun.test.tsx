import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { EngineDownloadEvent, GgufRequest, MemorySettings, QuickEvent } from "../api";
import { coming, HERE, MISSING, SOURCES } from "../listen.fixture";
import { listenModels } from "../ui/listenModels";
import { engineDownload, startEngineDownload } from "../ui/engineDownload";
import { FirstRun, type FirstRunApi } from "./FirstRun";
import { FOUND } from "./preview";

const GB = 1024 ** 3;

function setup(over: Partial<FirstRunApi> = {}, props: Partial<React.ComponentProps<typeof FirstRun>> = {}) {
  const io = {
    engineStatus: vi.fn(async () => ({ available: true }) as Awaited<ReturnType<FirstRunApi["engineStatus"]>>),
    machineFacts: vi.fn(async () => ({ chip: "Apple M4 Pro", memoryBytes: 48 * GB, osVersion: "macOS 26", freeBytes: 400 * GB })),
    scanLocalModels: vi.fn(async () => FOUND),
    setModelFolder: vi.fn(async () => FOUND),
    adoptLocalModel: vi.fn(async () => "qwen3-coder-30b"),
    engineDownload: vi.fn(async () => "x"),
    engineCancelDownload: vi.fn(async () => {}),
    enginePartialBytes: vi.fn(async () => 0),
    getMemorySettings: vi.fn(async (): Promise<MemorySettings> => ({ name: "", aboutYou: "", style: "", useMemories: true, suggest: true })),
    saveMemorySettings: vi.fn(async (s: MemorySettings) => s),
    quickAsk: vi.fn(async (_id: string, _model: string, _m: unknown, onEvent: (e: QuickEvent) => void) => {
      onEvent({ event: "delta", data: { text: "Hello, Dana!" } });
      onEvent({ event: "done" });
    }),
    cancelQuickAsk: vi.fn(async () => {}),
    listenSources: vi.fn(async () => ({ ...SOURCES, models: MISSING })),
    listenGetModels: vi.fn(async () => {}),
    listenStopModels: vi.fn(async () => {}),
    ...over,
  } satisfies FirstRunApi;
  const on = { onRefresh: vi.fn(), onUseModel: vi.fn(), onStart: vi.fn(), onBrowse: vi.fn(), onOpenSettings: vi.fn() };
  render(<FirstRun models={[]} loading={false} reachable={[]} io={io} pickFolder={async () => "/Volumes/Models"} {...on} {...props} />);
  return { io, ...on };
}
const click = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const empty = async () => ({ models: [], folders: FOUND.folders });

/** A download the test moves along by hand. */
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
});

describe("FirstRun", () => {
  it("goes from hello to a chat with a model that was already here", async () => {
    const t = setup();
    expect(await screen.findByText("The built-in engine is ready")).toBeTruthy();
    expect(await screen.findByText(/Found 5 chat models from 3 places, 3 ready to use/)).toBeTruthy();
    await click("Show where I looked");
    expect(screen.getByText("/Users/you/.ollama/models")).toBeTruthy();

    await userEvent.type(screen.getByLabelText("What should I call you?"), "Dana{Enter}");
    expect(await screen.findByRole("heading", { name: "Good to meet you, Dana." })).toBeTruthy();
    await userEvent.click(screen.getByRole("checkbox", { name: "Code" }));
    await userEvent.click(screen.getByRole("radio", { name: "This is my first time" }));
    await click("Continue");

    expect((await screen.findByRole("radio", { name: /qwen3-coder:30b/ })).getAttribute("aria-checked")).toBe("true");
    await click("Use qwen3-coder:30b");
    expect(t.io.adoptLocalModel).toHaveBeenCalledWith("ollama:qwen3-coder:30b");
    await waitFor(() => expect(t.onUseModel).toHaveBeenCalledWith("engine::qwen3-coder-30b"));

    await userEvent.click(await screen.findByRole("radio", { name: /^Short/ }));
    await click("Continue");
    const saved = t.io.saveMemorySettings.mock.lastCall![0];
    expect(saved).toMatchObject({ name: "Dana", style: "Keep answers short and direct." });
    expect(saved.aboutYou).toContain("mostly for code");

    expect(await screen.findByText("Hello, Dana!")).toBeTruthy();
    expect(t.io.quickAsk.mock.lastCall![1]).toBe("engine::qwen3-coder-30b");
    await click(/^Make a file/);
    expect(t.onStart).toHaveBeenCalledWith(expect.objectContaining({ title: "Make a file" }));
  });

  it("downloads a first model while the questions go on", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ scanLocalModels: empty, engineDownload: fetch }, { initialStep: 2 });
    await click(await screen.findByText("Download Qwen3 Coder 30B").then(() => "Download Qwen3 Coder 30B"));
    expect(fetch.mock.lastCall![0]).toEqual({ name: "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M", repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF", files: ["Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf"] });
    held.send({ event: "progress", data: { file: "f", done: 4 * GB, total: 16 * GB, bytesPerSec: 100_000_000 } });
    expect((await screen.findByRole("progressbar", { name: "Getting Qwen3 Coder 30B" })).getAttribute("aria-valuenow")).toBe("25");
    expect(screen.getByText(/4\.0 GB of 16 GB · 100 MB\/s · about 2 min left/)).toBeTruthy();
    await click("Continue");
    expect(await screen.findByRole("heading", { name: "Almost there." })).toBeTruthy();
    expect(t.io.quickAsk).not.toHaveBeenCalled();
    // Going in early leaves the download running.
    await click("Go to Outrein");
    expect(t.onStart).toHaveBeenCalledWith(null);
    expect(t.io.engineCancelDownload).not.toHaveBeenCalled();
    held.finish("Qwen3-Coder-30B-A3B-Instruct-Q4_K_M");
    await waitFor(() => expect(t.onUseModel).toHaveBeenCalledWith("engine::Qwen3-Coder-30B-A3B-Instruct-Q4_K_M"));
    expect(await screen.findByText("Hello, Dana!")).toBeTruthy();
  });

  it("makes way when another model is picked mid-download", async () => {
    const { held, engineDownload: fetch } = heldDownload();
    const t = setup({ scanLocalModels: empty, engineDownload: fetch }, { initialStep: 2 });
    t.io.engineCancelDownload.mockImplementation(async () => held.fail("Download stopped."));
    await screen.findByText("Download Qwen3 Coder 30B");
    await click("Download Qwen3 Coder 30B");
    await click("Back");
    await userEvent.click(await screen.findByRole("radio", { name: /gpt-oss 20B/ }));
    await click("Download gpt-oss 20B");
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
    expect(engineDownload.get()?.label).toBe("gpt-oss 20B");
    held.finish("gpt-oss-20b-MXFP4");
    await waitFor(() => expect(t.onUseModel).toHaveBeenCalledWith("engine::gpt-oss-20b-MXFP4"));
    expect(t.onUseModel).toHaveBeenCalledTimes(1);
  });

  it("says why a model isn't ready, and tries again", async () => {
    const t = setup({ adoptLocalModel: vi.fn(() => Promise.reject("That model isn't there any more. Look again.")) }, { initialStep: 2 });
    await screen.findByText("Use qwen3-coder:30b");
    await click("Use qwen3-coder:30b");
    await click("Continue");
    expect((await screen.findByRole("alert")).textContent).toContain("isn't there any more");
    t.io.adoptLocalModel.mockResolvedValue("qwen3-coder-30b");
    await click("Try again");
    expect(await screen.findByText("Hello, Dana!")).toBeTruthy();
  });

  it("offers another model when the first one can't answer", async () => {
    setup(
      { quickAsk: vi.fn(async (_i: string, _m: string, _q: unknown, onEvent: (e: QuickEvent) => void) => onEvent({ event: "error", data: { message: "failed to load" } })) },
      { initialStep: 2 },
    );
    await screen.findByText("Use qwen3-coder:30b");
    await click("Use qwen3-coder:30b");
    await click("Continue");
    expect(await screen.findByText(/didn't answer: failed to load/)).toBeTruthy();
    await click("Choose another model");
    expect(await screen.findByRole("heading", { name: "Let's pick a model." })).toBeTruthy();
  });

  it("can be skipped at once, saving nothing", async () => {
    const t = setup();
    await click("Skip setup");
    expect(t.onStart).toHaveBeenCalledWith(null);
    expect(t.io.saveMemorySettings).not.toHaveBeenCalled();
  });

  it("looks in another folder", async () => {
    const t = setup({ scanLocalModels: empty }, { initialStep: 2 });
    await screen.findByText("Download your first model");
    await click("Look in another folder…");
    expect(t.io.setModelFolder).toHaveBeenCalledWith("/Volumes/Models", true);
    expect(await screen.findByRole("radio", { name: /llama3.2:3b/ })).toBeTruthy();
  });

  it("still works when the checks fail", async () => {
    const no = () => Promise.reject("no");
    setup({ engineStatus: no, machineFacts: no, scanLocalModels: no });
    expect(await screen.findByText("Couldn't look for models on this Mac")).toBeTruthy();
    await click("Continue");
    await click("Continue");
    expect(await screen.findByText(/needs a model server/)).toBeTruthy();
    await click("Choose later");
    await click("Continue");
    expect(await screen.findByText("You need a model before you can chat.")).toBeTruthy();
  });
});

describe("the question about calls", () => {
  const yes = () => userEvent.click(screen.getByRole("radio", { name: "Yes, I'd like that" }));
  const show = (m: typeof MISSING) => act(() => listenModels.set(m));

  it("gets both models and follows them to the end", async () => {
    const t = setup({}, { initialStep: 1 });
    expect(await screen.findByText(/two models of its own, 1.1 GB together/)).toBeTruthy();
    await yes();
    await click("Continue");
    expect(await screen.findByText("Nemotron-3-Diarization")).toBeTruthy();
    expect(screen.getByText("They start downloading when you continue, 1.1 GB in all.")).toBeTruthy();
    expect(t.io.listenGetModels).not.toHaveBeenCalled();
    await screen.findByText("Use qwen3-coder:30b");
    await click("Use qwen3-coder:30b");
    expect(t.io.listenGetModels).toHaveBeenCalledOnce();
    show(coming((MISSING.models[0].total + MISSING.models[1].total) / 2));
    expect(screen.getByRole("progressbar", { name: "Getting the models for calls" }).getAttribute("aria-valuenow")).toBe("50");
    await click("Continue");
    expect(await screen.findByText("Downloading the models for calls")).toBeTruthy();
    await click("Stop");
    expect(t.io.listenStopModels).toHaveBeenCalledOnce();
    show({ ...coming(563e6), running: false, error: "Could not reach Hugging Face" });
    expect(screen.getByRole("alert").textContent).toContain("Could not reach Hugging Face");
    await click("Try again");
    expect(t.io.listenGetModels).toHaveBeenCalledTimes(2);
    show(HERE);
    expect(screen.getByText("I can listen to your calls")).toBeTruthy();
  });

  it("downloads nothing when they are here already", async () => {
    const t = setup({ listenSources: vi.fn(async () => ({ ...SOURCES, models: HERE })) }, { initialStep: 1 });
    expect(await screen.findByText(/already here/)).toBeTruthy();
    await yes();
    await click("Continue");
    await click(await screen.findByText("Use qwen3-coder:30b").then(() => "Use qwen3-coder:30b"));
    await click("Continue");
    expect(await screen.findByText("I can listen to your calls")).toBeTruthy();
    expect(t.io.listenGetModels).not.toHaveBeenCalled();
  });

  it("downloads nothing for a no, and stops when a yes becomes a no", async () => {
    const t = setup({}, { initialStep: 1 });
    await screen.findByText(/Should I listen to your calls/);
    await yes();
    await click("Continue");
    await click(await screen.findByText("Use qwen3-coder:30b").then(() => "Use qwen3-coder:30b"));
    show(coming(1e6));
    await click("Back");
    await click("Back");
    await userEvent.click(screen.getByRole("radio", { name: "Not now" }));
    await click("Continue");
    expect(t.io.listenStopModels).toHaveBeenCalledOnce();
    expect(screen.queryByText("For your calls")).toBeNull();
    show({ ...coming(1e6), running: false });
    await click("Use qwen3-coder:30b");
    expect(t.io.listenGetModels).toHaveBeenCalledOnce();
  });

  it("isn't asked where Outrein can't listen", async () => {
    const t = setup({ listenSources: vi.fn(async () => ({ ...SOURCES, problem: "Listening to a call needs macOS 14.4 or later.", models: MISSING })) }, { initialStep: 1 });
    await waitFor(() => expect(t.io.listenSources).toHaveBeenCalled());
    await screen.findByText("What brings you here? Pick as many as you like.");
    expect(screen.queryByText(/Should I listen/)).toBeNull();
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
