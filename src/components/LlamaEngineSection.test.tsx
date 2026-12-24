import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import type { LlamaStatus } from "../api";
import { BackendsSection } from "./BackendsSection";
import { engineLine, LlamaEngineSection } from "./LlamaEngineSection";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

const base: LlamaStatus = {
  available: true,
  problem: null,
  running: false,
  port: null,
  version: "b13581",
  modelsDir: "/data/llm/models",
  models: [],
  context: 16384,
  lastError: null,
  logPath: "/data/llm/logs/engine.log",
};

describe("built-in engine", () => {
  it("says what it is doing", () => {
    expect(engineLine(base)).toBe("Ready. Add a model to start.");
    const one = { ...base, models: [{ name: "Qwen3-8B-Q4_K_M", size: 5e9, path: "/m/q.gguf" }] };
    expect(engineLine(one)).toBe("Starts when you pick one of its models.");
    expect(engineLine({ ...one, running: true, port: 5000 })).toBe("Running · 16,384 token context");
    expect(engineLine({ ...base, available: false, problem: "This build of Outrein was made without the engine." })).toContain("without");
    expect(engineLine({ ...one, lastError: "The built-in engine stopped" })).toContain("stopped");
  });

  it("lists models with a delete button and the actions", () => {
    render(<LlamaEngineSection fixture={{ ...base, models: [{ name: "Qwen3-8B-Q4_K_M", size: 5_000_000_000, path: "/m/q.gguf" }] }} />);
    const section = within(screen.getByRole("region", { name: "Built-in engine" }));
    expect(section.getByText("llama.cpp b13581")).toBeTruthy();
    expect(section.getByText("Qwen3-8B-Q4_K_M")).toBeTruthy();
    expect(section.getByRole("button", { name: "Delete Qwen3-8B-Q4_K_M" })).toBeTruthy();
    expect(section.getByRole("button", { name: "Add GGUF file…" })).toBeTruthy();
    expect(section.getByRole("button", { name: "Restart" })).toBeTruthy();
  });

  it("offers the part a model was published without", () => {
    const request = { name: "table", repo: "u/q", files: ["t.gguf_file"], forModel: "q-no-ple" };
    const m = { name: "q-no-ple", size: 25e9, path: "/m/q.gguf" };
    const { rerender } = render(<LlamaEngineSection fixture={{ ...base, models: [{ ...m, missingTable: { request, sizeBytes: 11_520_258_240 } }] }} />);
    expect(screen.getByText(/Can't run yet/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Get the missing part of q-no-ple" })).toBeTruthy();
    rerender(<LlamaEngineSection key="b" fixture={{ ...base, models: [{ ...m, missingTable: { request: null, sizeBytes: null } }] }} />);
    expect(screen.getByText(/doesn't know where to get it/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /missing part/ })).toBeNull();
  });

  it("suggests models that fit this Mac and aren't downloaded yet", () => {
    const { unmount } = render(<LlamaEngineSection ramBytes={16 * 1024 ** 3} fixture={base} />);
    expect(screen.getByRole("button", { name: "Download Qwen3.5 4B" })).toBeTruthy();
    expect(screen.getByText(/Fits this Mac's 16 GB/)).toBeTruthy();
    unmount();
    render(<LlamaEngineSection ramBytes={16 * 1024 ** 3} fixture={{ ...base, models: [{ name: "Qwen3.5-4B-Q4_K_M", size: 5e9, path: "/m/q.gguf" }] }} />);
    expect(screen.queryByRole("button", { name: "Download Qwen3.5 4B" })).toBeNull();
  });

  it("hides the actions when this build has no engine", () => {
    render(<LlamaEngineSection fixture={{ ...base, available: false, problem: "This build of Outrein was made without the engine." }} />);
    expect(screen.getByRole("status").textContent).toContain("without the engine");
    expect(screen.queryByRole("button", { name: "Add GGUF file…" })).toBeNull();
  });

  it("shows the engine as a server with only an on/off switch", () => {
    const onChange = vi.fn();
    render(
      <BackendsSection
        backends={[{ id: "engine", name: "Built-in", kind: "engine", baseUrl: "", apiKey: null, enabled: true, builtin: true }]}
        onChange={onChange}
      />,
    );
    const row = within(screen.getByRole("region", { name: "Built-in server" }));
    expect(row.getByRole("switch", { name: "Enable Built-in" })).toBeTruthy();
    expect(row.queryByLabelText("URL")).toBeNull();
    expect(row.queryByRole("button", { name: /Test/ })).toBeNull();
  });
});
