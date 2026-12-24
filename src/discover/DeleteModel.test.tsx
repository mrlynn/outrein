import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api, type DownloadedExtra, type ExplorePage, type LocalModel, type MachineFacts, type ModelEntry, type ModelRemoval } from "../api";
import { ExploreView } from "../components/ExploreView";
import { engineDownload, startEngineDownload } from "../ui/engineDownload";
import { removalLines } from "./DeleteModel";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn(), openUrl: vi.fn() }));

const removal = (over: Partial<ModelRemoval> = {}): ModelRemoval => ({
  freedBytes: 5e9,
  tableBytes: 0,
  shared: false,
  keepers: [],
  usedBy: [],
  busy: null,
  ...over,
});

describe("what a delete says it does", () => {
  it("gives the space it frees", () => {
    expect(removalLines("engine::m", 5e9, removal())).toEqual(["This frees 5.0 GB. You can download it again later."]);
  });

  it("doesn't promise space another app still holds", () => {
    const [line] = removalLines("engine::m", 5e9, removal({ freedBytes: 0, shared: true, keepers: [{ source: "ollama", name: "qwen3:8b" }] }));
    expect(line).toBe("Ollama (qwen3:8b) uses the same file and keeps it, so this frees no space.");
    expect(removalLines("engine::m", 5e9, removal({ freedBytes: 0, shared: true }))[0]).toContain("somewhere else on this Mac");
  });

  it("tells who loses the model", () => {
    const text = removalLines("ollama::m", 5e9, removal({ usedBy: ["Wren", "Rook"] })).join(" ");
    expect(text).toContain("other apps that use Ollama");
    expect(text).toContain("Wren and Rook are set to use it");
  });

  it("counts a lookup table, and makes no promise it can't check", () => {
    expect(removalLines("engine::m", 25e9, removal({ freedBytes: 36.9e9, tableBytes: 11.5e9 })).join(" ")).toContain("11.5 GB lookup table");
    expect(removalLines("ollama::m", 5e9, removal({ freedBytes: null }))[0]).toContain("up to 5.0 GB");
  });
});

const ready = (backendId: string, name: string, size: number) =>
  ({ key: `${backendId}::${name}`, name, backendId, backendName: backendId === "engine" ? "Built-in" : "LM Studio", size, parameterSize: null, quantization: null }) as ModelEntry;
const extra = (over: Partial<DownloadedExtra>): DownloadedExtra => ({ id: "x", kind: "image", name: "x", sizeBytes: 1e9, neededBy: [], busy: false, ...over });

function renderDevice(extras: DownloadedExtra[] = [], fixtureRemoval?: ModelRemoval) {
  const onModelsChanged = vi.fn();
  const found = { id: "lmstudio:mistral", name: "mistral", source: "lmstudio", kind: "chat", format: "gguf", path: "/m", files: ["/m"], sizeBytes: 14e9, quant: null, inEngine: false, problem: null } as unknown as LocalModel;
  render(
    <ExploreView
      active
      startOn="device"
      onCompare={() => {}}
      onModelsChanged={onModelsChanged}
      fixturePage={{ installed: [], explainers: [], detectedVramGb: 24 } as ExplorePage}
      fixtureDevice={{
        models: [ready("engine", "small", 2e9), ready("engine", "big", 9e9), ready("lm", "other", 1e9)],
        scan: { models: [found], folders: [] },
        facts: { chip: "", memoryBytes: null, osVersion: "", freeBytes: 1e11 } as MachineFacts,
        extras,
        removal: fixtureRemoval,
      }}
    />,
  );
  return onModelsChanged;
}

describe("models on this Mac", () => {
  afterEach(() => vi.restoreAllMocks());

  it("deletes only after a yes, largest model first in the list", async () => {
    const user = userEvent.setup();
    vi.spyOn(api, "modelRemoval").mockResolvedValue(removal({ freedBytes: 9e9 }));
    const del = vi.spyOn(api, "deleteModel").mockResolvedValue();
    const changed = renderDevice();
    const rows = within(screen.getByRole("region", { name: "Ready to chat" })).getAllByRole("button");
    expect(rows[0].getAttribute("aria-label")).toBe("big, in Built-in");

    await user.click(screen.getByRole("button", { name: "Delete…" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByText(/This frees 9.0 GB/)).toBeTruthy();
    expect(del).not.toHaveBeenCalled();
    await user.click(dialog.getByRole("button", { name: "Delete" }));
    expect(del).toHaveBeenCalledWith("engine::big");
    await waitFor(() => expect(changed).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("holds back while something uses the model, and shows why a delete failed", async () => {
    const user = userEvent.setup();
    const ask = vi.spyOn(api, "modelRemoval").mockResolvedValue(removal({ busy: "“Plans” is using big." }));
    vi.spyOn(api, "deleteModel").mockRejectedValue("Ollama isn't running.");
    renderDevice();
    await user.click(screen.getByRole("button", { name: "Delete…" }));
    expect(await screen.findByText("“Plans” is using big.")).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Delete" }).disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    ask.mockResolvedValue(removal());
    await user.click(screen.getByRole("button", { name: "Delete…" }));
    await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Delete" }).disabled).toBe(false));
    await user.click(screen.getByRole("button", { name: "Delete" }));
    expect(await screen.findByText("Ollama isn't running.")).toBeTruthy();
  });

  it("leaves other apps' models to them", async () => {
    const user = userEvent.setup();
    renderDevice();
    await user.click(screen.getByRole("button", { name: "mistral, found in LM Studio" }));
    expect(screen.queryByRole("button", { name: "Delete…" })).toBeNull();
    expect(screen.getByText(/Delete it in LM Studio/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "other, in LM Studio" }));
    expect(screen.queryByRole("button", { name: "Delete…" })).toBeNull();
  });

  it("clears a stopped download, and its card in the sidebar", async () => {
    const user = userEvent.setup();
    await startEngineDownload({ name: "half", repo: "a/b", files: ["half.gguf"] }, "Half", () => Promise.reject(new Error("Download stopped."))).catch(() => {});
    expect(engineDownload.ended()?.state).toBe("unfinished");
    const del = vi.spyOn(api, "deleteDownloadedExtra").mockResolvedValue();
    renderDevice([
      extra({ id: "unfinished:half", kind: "unfinished", name: "half", sizeBytes: 3e9 }),
      extra({ id: "table:t", kind: "table", name: "t", neededBy: ["big"] }),
    ]);
    await user.click(screen.getByRole("button", { name: "t, lookup table" }));
    expect(screen.getByText(/big can't run without it/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Delete…" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "half, unfinished download" }));
    await user.click(screen.getByRole("button", { name: "Delete…" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
    expect(del).toHaveBeenCalledWith("unfinished:half");
    await waitFor(() => expect(engineDownload.ended()).toBeNull());
  });
});
