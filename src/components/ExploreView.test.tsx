import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { ExplorePage, GgufVariant, ModelProfile } from "../api";
import { ExploreView } from "./ExploreView";

const RAW = 'pull model manifest: 400: {"error":"Repository is not GGUF or is not compatible with llama.cpp"}';

const PAGE: ExplorePage = {
  installed: [],
  hub: [],
  hubError: null,
  hubFromCache: false,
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
      startOnDetail
      fixturePullError={pullError}
    />,
  );
}

describe("non-GGUF model page", () => {
  it("hides Install for the repo and offers a GGUF variant instead", () => {
    renderDetail(profile());
    expect(screen.getByText(/original weights only/)).toBeTruthy();
    expect(screen.getByText(/will not fit/)).toBeTruthy();
    expect(screen.getAllByText("Q2_K").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Install deepseek-ai/DeepSeek-V3.2" })).toBeNull();
    expect(screen.getByRole("button", { name: "Install bartowski/DeepSeek-V3.2-GGUF" })).toBeTruthy();
    expect(screen.getByText(/bartowski/)).toBeTruthy();
    expect(screen.getAllByText("May spill").length).toBeGreaterThan(0);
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
