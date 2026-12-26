import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type EngineDownloadEvent, type ExplorePage, type GgufVariant, type HubPage, type HubRow, type LocalModel, type ModelProfile } from "../api";
import { ExploreView } from "./ExploreView";

const RAW = 'pull model manifest: 400: {"error":"Repository is not GGUF or is not compatible with llama.cpp"}';

const PAGE: ExplorePage = {
  installed: [],
  explainers: [],
  detectedVramGb: 24,
};

function variant(id: string, publisher: string): GgufVariant {
  return {
    id,
    publisher,
    pullName: `hf.co/${id}:Q2_K`,
    quant: "Q2_K",
    sizeBytes: 228_000_000_000,
    fit: "spill",
    files: [
      { filename: "DeepSeek-V3.2-Q2_K.gguf", size: 228_000_000_000, quant: "Q2_K" },
      { filename: "DeepSeek-V3.2-Q4_K_M.gguf", size: 405_000_000_000, quant: "Q4_K_M" },
    ],
  };
}

function profile(over: Partial<ModelProfile> = {}): ModelProfile {
  return {
    id: "hf:deepseek-ai/DeepSeek-V3.2",
    source: "Hugging Face",
    name: "deepseek-ai/DeepSeek-V3.2",
    publisher: "deepseek-ai",
    family: "deepseek_v3",
    architecture: "DeepseekV3ForCausalLM",
    parameterCount: 685_000_000_000,
    parameterLabel: "685B",
    contextLength: 163840,
    quantization: null,
    quantizationNote: "No quantization was listed.",
    license: "mit",
    chatTemplate: null,
    toolCalling: "unknown",
    toolCallingNote: "Tool calling was not declared.",
    vramBytes: 242_746_875_000,
    fit: "spill",
    fitNote: "Even Q2_K is larger than the 24.0 GB budget on this machine, so it will not fit in VRAM at any common quantization.",
    benchmarks: [],
    links: [],
    summary: "deepseek-ai/DeepSeek-V3.2 is a 685B model.",
    modelfile: null,
    parameters: null,
    gguf: [],
    downloads: 1200000,
    likes: 8400,
    baseModel: null,
    tags: ["safetensors"],
    pullName: null,
    installed: false,
    readmeExcerpt: null,
    pipeline: "text-generation",
    cached: false,
    explainers: [],
    pullable: false,
    pullNote: "This repo has the original weights only. Ollama needs a GGUF version.",
    quantEstimates: [{ quant: "Q2_K", bytes: 242_746_875_000, fit: "spill" }],
    variants: [variant("bartowski/DeepSeek-V3.2-GGUF", "bartowski")],
    variantsNote: null,
    ...over,
  };
}

function renderDetail(detail: ModelProfile, pullError?: string) {
  return render(
    <ExploreView
      active
      onCompare={() => {}}
      fixturePage={PAGE}
      fixtureDetail={detail}
      fixtureEngine={[]}
      startOnDetail
      fixturePullError={pullError}
    />,
  );
}

describe("non-GGUF model page", () => {
  it("offers the repos that package it, smallest version first when none fits", async () => {
    const user = userEvent.setup();
    renderDetail(profile());
    expect(screen.queryByText(/original weights only/)).toBeNull();
    expect(screen.getByText(/Needs more memory than this Mac has/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /^Version: Q2_K/ }));
    expect(screen.getAllByRole("menuitem").map((i) => i.textContent)).toEqual([expect.stringContaining("Q2_K"), expect.stringContaining("Q4_K_M")]);
  });

  it("says so when nobody has packaged it", () => {
    renderDetail(profile({ variants: [] }));
    expect(screen.getByText(/original weights only/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Download/ })).toBeNull();
  });

  it("shows a friendly pull error and keeps the raw text under Details", async () => {
    const user = userEvent.setup();
    renderDetail(profile({ pullable: true, pullName: "hf.co/deepseek-ai/DeepSeek-V3.2", pullNote: null, variants: [] }), RAW);
    expect(screen.getByRole("alert").textContent).toMatch(/not a GGUF build/);
    expect(screen.getByRole("alert").textContent).toMatch(/GGUF version/);
    expect(screen.queryByText(/llama\.cpp/)).toBeNull();

    const details = screen.getByRole("button", { name: "Details" });
    details.focus();
    await user.keyboard("{Enter}");
    expect(screen.getByText(/not compatible with llama\.cpp/)).toBeTruthy();
    expect(details.getAttribute("aria-expanded")).toBe("true");

    await user.keyboard("{Enter}");
    expect(screen.queryByText(/llama\.cpp/)).toBeNull();
    expect(details.getAttribute("aria-expanded")).toBe("false");
  });
});

function hubRow(name: string, over: Partial<HubRow> = {}): HubRow {
  return {
    id: `hf:unsloth/${name}-GGUF`,
    repo: `unsloth/${name}-GGUF`,
    name,
    publisher: "unsloth",
    baseModel: null,
    downloads: 10,
    likes: 1,
    createdAt: null,
    license: null,
    parameterLabel: null,
    contextLength: null,
    estimateBytes: 5e9,
    fit: "fits",
    tooBig: false,
    capabilities: [],
    flags: [],
    installed: false,
    featured: false,
    vetting: null,
    ...over,
  };
}

describe("Models", () => {
  afterEach(() => vi.restoreAllMocks());

  const HUB: HubPage = {
    fromCache: false,
    budgetGb: 32,
    budgetTypical: false,
    rows: [hubRow("Small-8B", { capabilities: ["tools"] }), hubRow("Seer-12B", { capabilities: ["vision"] }), hubRow("Giant-700B", { tooBig: true })],
  };
  const FILE = { filename: "Small-8B-Q4_K_M.gguf", size: 5e9, quant: "Q4_K_M" };
  const renderHub = (props: Partial<Parameters<typeof ExploreView>[0]> = {}) =>
    render(
      <ExploreView
        active
        onCompare={() => {}}
        fixturePage={PAGE}
        fixtureHub={HUB}
        fixtureEngine={[]}
        fixtureDetail={profile({ gguf: [FILE], variants: [], pullable: true })}
        {...props}
      />,
    );

  it("titles the screen Models", () => {
    renderHub();
    expect(screen.getByRole("heading", { name: "Models" })).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Model hub" })).toBeNull();
  });

  it("holds back models too big for this Mac until asked", async () => {
    const user = userEvent.setup();
    renderHub();
    expect(screen.queryByRole("button", { name: /^Giant-700B/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Show 1 more too big for this Mac" }));
    expect(screen.getByRole("button", { name: /^Giant-700B.*too big for this Mac/ })).toBeTruthy();
  });

  it("opens on models that read images when asked for one", () => {
    renderHub({ openVisionToken: 1 });
    expect(screen.getByRole("button", { name: /^Seer-12B/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Small-8B/ })).toBeNull();
  });

  it("downloads the chosen version into the engine and shows how far it is", async () => {
    const user = userEvent.setup();
    let send: (e: EngineDownloadEvent) => void = () => {};
    let finish: (name: string) => void = () => {};
    const start = vi.spyOn(api, "engineDownload").mockImplementation((_request, onEvent) => {
      send = onEvent;
      return new Promise((resolve) => (finish = resolve));
    });
    renderHub();
    await user.click(screen.getByRole("button", { name: "Download Small-8B-Q4_K_M" }));
    expect(start.mock.calls[0][0]).toEqual({ name: "Small-8B-Q4_K_M", repo: "unsloth/Small-8B-GGUF", files: [FILE.filename] });
    act(() => send({ event: "progress", data: { file: FILE.filename, done: 2.5e9, total: 5e9, bytesPerSec: 1e8 } }));
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("50");
    await act(async () => finish("Small-8B-Q4_K_M"));
    await waitFor(() => expect(screen.queryByRole("progressbar")).toBeNull());
  });

  it("offers a chat with a version the engine already has", async () => {
    const user = userEvent.setup();
    const onChat = vi.fn();
    renderHub({ fixtureEngine: [{ name: "Small-8B-Q4_K_M", size: 5e9, path: "/m/s.gguf" }], onChat });
    await user.click(screen.getByRole("button", { name: "Chat with it" }));
    expect(onChat).toHaveBeenCalledWith("engine::Small-8B-Q4_K_M");
  });

  it("puts a model found on disk to use without another download", async () => {
    const user = userEvent.setup();
    const onChat = vi.fn();
    vi.spyOn(api, "adoptLocalModel").mockResolvedValue("mistral");
    const model = { id: "lm:1", name: "Mistral", source: "lmstudio", format: "gguf", kind: "chat", path: "/m.gguf", files: [], sizeBytes: 1e9, quant: "Q4_K_M", inEngine: false, problem: null } as unknown as LocalModel;
    renderHub({
      startOn: "device",
      onChat,
      fixtureDevice: { models: [], scan: { models: [model], folders: [] }, facts: { chip: "", memoryBytes: null, osVersion: "", freeBytes: null } },
    });
    await user.click(within(screen.getByRole("region", { name: "Mistral" })).getByRole("button", { name: "Use in Outrein" }));
    expect(api.adoptLocalModel).toHaveBeenCalledWith("lm:1");
    await waitFor(() => expect(onChat).toHaveBeenCalledWith("engine::mistral"));
  });
});
