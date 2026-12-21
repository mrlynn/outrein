import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Onboarding, STARTERS } from "./Onboarding";
import { formatGB, recommendModels } from "../ui/recommend";
import type { EngineDownloadEvent, GgufRequest, ModelEntry, PullEvent } from "../api";

const GB = 1024 ** 3;

function model(name: string): ModelEntry {
  return {
    key: `ollama::${name}`,
    name,
    backendId: "ollama",
    backendName: "Ollama",
    size: 5 * GB,
    parameterSize: "8B",
    quantization: "Q4_K_M",
    loaded: false,
    sizeVram: null,
    expiresAt: null,
    fit: null,
    family: null,
  };
}

function setup(props: Partial<React.ComponentProps<typeof Onboarding>> = {}) {
  const handlers = {
    onRefresh: vi.fn(),
    onUseModel: vi.fn(),
    onStart: vi.fn(),
    onOpenSettings: vi.fn(),
  };
  render(
    <Onboarding
      models={[]}
      loading={false}
      reachable={["Ollama"]}
      currentModel=""
      ramBytes={16 * GB}
      {...handlers}
      {...props}
    />,
  );
  return handlers;
}

describe("recommendModels", () => {
  it("picks by memory, biggest first", () => {
    expect(recommendModels(128 * GB)[0].name).toBe("gpt-oss:120b");
    expect(recommendModels(64 * GB)[0].name).toBe("qwen3-coder:30b");
    expect(recommendModels(24 * GB)[0].name).toBe("gpt-oss:20b");
    expect(recommendModels(16 * GB)[0].name).toBe("qwen3:8b");
    expect(recommendModels(8 * GB)[0].name).toBe("qwen3:4b");
  });

  it("treats unknown memory as 16 GB and always offers an alternative", () => {
    expect(recommendModels(null)[0].name).toBe("qwen3:8b");
    for (const ram of [8, 16, 24, 64, 128]) {
      const recs = recommendModels(ram * GB);
      expect(recs.length).toBeGreaterThan(1);
      // Never suggest a first download bigger than the memory it has to fit in.
      expect(recs[0].sizeBytes).toBeLessThan(ram * GB * 0.75);
    }
  });

  it("gives every pick a GGUF build for the built-in engine", () => {
    for (const ram of [8, 16, 24, 64, 128]) {
      for (const rec of recommendModels(ram * GB)) {
        expect(rec.gguf.repo).toMatch(/^[\w.-]+\/[\w.-]+-GGUF$/);
        expect(rec.gguf.files.every((f) => f.endsWith(".gguf"))).toBe(true);
        expect(rec.gguf.name).not.toMatch(/[/.]{2}|^\./);
      }
    }
  });

  it("formats sizes", () => {
    expect(formatGB(16 * GB)).toBe("16 GB");
    expect(formatGB(5.2 * GB)).toBe("5.2 GB");
  });
});

describe("Onboarding", () => {
  it("asks for a server when none answers", async () => {
    const h = setup({ reachable: [] });
    expect(screen.getByRole("heading", { name: "Find a model server" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "Ollama" }).getAttribute("href")).toBe("https://ollama.com/download");
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(h.onRefresh).toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Add a server…" }));
    expect(h.onOpenSettings).toHaveBeenCalled();
    expect((screen.getByRole("button", { name: "Start a new chat" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("recommends a model for this Mac and shows download progress", async () => {
    let send: (e: PullEvent) => void = () => {};
    let finish: () => void = () => {};
    const pull = vi.fn(
      (_name: string, onEvent: (e: PullEvent) => void) =>
        new Promise<void>((resolve) => {
          send = onEvent;
          finish = resolve;
        }),
    );
    const h = setup({ pull });
    expect(screen.getByText(/This Mac has 16 GB of memory/)).toBeTruthy();
    expect(screen.getByText("Recommended")).toBeTruthy();

    await userEvent.click(screen.getByRole("button", { name: "Download Qwen3 8B" }));
    expect(pull).toHaveBeenCalledWith("qwen3:8b", expect.any(Function));
    expect((screen.getByRole("button", { name: "Download Gemma 3 4B" }) as HTMLButtonElement).disabled).toBe(true);

    send({ event: "progress", data: { status: "pulling layer", completed: 2 * GB, total: 4 * GB } });
    const bar = await screen.findByRole("progressbar", { name: "Downloading qwen3:8b" });
    expect(bar.getAttribute("aria-valuenow")).toBe("50");
    expect(screen.getByText(/pulling layer/)).toBeTruthy();

    finish();
    await waitFor(() => expect(h.onUseModel).toHaveBeenCalledWith("ollama::qwen3:8b"));
    expect(h.onRefresh).toHaveBeenCalled();
  });

  it("says so when a download fails", async () => {
    const pull = vi.fn(() => Promise.reject("model not found"));
    setup({ pull });
    await userEvent.click(screen.getByRole("button", { name: "Download Qwen3 8B" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Couldn't download qwen3:8b: model not found");
  });

  it("offers no download button for servers other than Ollama", () => {
    setup({ reachable: ["LM Studio"] });
    expect(screen.getByText(/Download one in your server's app/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Download / })).toBeNull();
  });

  it("lets the person pick an installed model and start from a starter", async () => {
    const h = setup({ models: [model("qwen3:8b"), model("gemma3:4b")], currentModel: "ollama::qwen3:8b" });
    expect(screen.getByRole("radio", { name: /qwen3:8b/ }).getAttribute("aria-checked")).toBe("true");
    await userEvent.click(screen.getByRole("radio", { name: /gemma3:4b/ }));
    expect(h.onUseModel).toHaveBeenCalledWith("ollama::gemma3:4b");

    const plan = STARTERS.find((s) => s.mode === "plan")!;
    await userEvent.click(screen.getByRole("button", { name: new RegExp(plan.title) }));
    expect(h.onStart).toHaveBeenCalledWith(plan);
    await userEvent.click(screen.getByRole("button", { name: "Start a new chat" }));
    expect(h.onStart).toHaveBeenLastCalledWith(null);
  });

  describe("with the built-in engine", () => {
    it("is ready without any server and downloads from Hugging Face", async () => {
      let send: (e: EngineDownloadEvent) => void = () => {};
      let finish: (name: string) => void = () => {};
      const download = vi.fn(
        (_req: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) =>
          new Promise<string>((resolve) => {
            send = onEvent;
            finish = resolve;
          }),
      );
      const cancelDownload = vi.fn(() => Promise.resolve());
      const h = setup({ reachable: [], engineAvailable: true, download, cancelDownload });
      expect(screen.getByRole("heading", { name: "The built-in engine is ready" })).toBeTruthy();
      expect(screen.queryByRole("button", { name: "Check again" })).toBeNull();

      await userEvent.click(screen.getByRole("button", { name: "Download Qwen3 8B" }));
      expect(download).toHaveBeenCalledWith(
        { name: "Qwen3-8B-Q4_K_M", repo: "Qwen/Qwen3-8B-GGUF", files: ["Qwen3-8B-Q4_K_M.gguf"], sizeBytes: expect.any(Number) },
        expect.any(Function),
      );
      send({ event: "progress", data: { file: "Qwen3-8B-Q4_K_M.gguf", done: 1 * GB, total: 4 * GB, bytesPerSec: 50_000_000 } });
      const bar = await screen.findByRole("progressbar", { name: "Downloading qwen3:8b" });
      expect(bar.getAttribute("aria-valuenow")).toBe("25");
      expect(screen.getByText(/Downloading from Hugging Face/)).toBeTruthy();
      await userEvent.click(screen.getByRole("button", { name: "Stop" }));
      expect(cancelDownload).toHaveBeenCalled();

      finish("Qwen3-8B-Q4_K_M");
      await waitFor(() => expect(h.onUseModel).toHaveBeenCalledWith("engine::Qwen3-8B-Q4_K_M"));
      expect(h.onRefresh).toHaveBeenCalled();
    });

    it("names the other servers it found too", () => {
      setup({ reachable: ["Ollama"], engineAvailable: true });
      expect(screen.getByRole("heading", { name: "Ready: the built-in engine and Ollama" })).toBeTruthy();
    });

    it("offers downloads even when only LM Studio answers", () => {
      setup({ reachable: ["LM Studio"], engineAvailable: true });
      expect(screen.getByRole("button", { name: "Download Qwen3 8B" })).toBeTruthy();
    });
  });
});
