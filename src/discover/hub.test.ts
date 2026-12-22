import { describe, expect, it } from "vitest";
import type { HubRow, LocalModel, LocalScan, ModelEntry } from "../api";
import { deviceOf, filterRows, rowWarning, sourceLabel } from "./hub";

const row = (name: string, over: Partial<HubRow> = {}) => ({ name, capabilities: [], flags: [], tooBig: false, ...over }) as unknown as HubRow;

describe("filterRows", () => {
  const rows = [row("a", { capabilities: ["tools"] }), row("big", { capabilities: ["tools"], tooBig: true }), row("b"), row("huge", { tooBig: true })];

  it("holds back what is too big, and counts only what the other filters let through", () => {
    const { shown, tooBig } = filterRows(rows, { fits: true, capabilities: ["tools"] });
    expect(shown.map((r) => r.name)).toEqual(["a"]);
    expect(tooBig).toBe(1);
  });

  it("shows everything once asked", () => {
    expect(filterRows(rows, { fits: false, capabilities: [] }).shown).toHaveLength(4);
  });
});

it("marks uploads a person should know about", () => {
  expect(rowWarning(row("x", { flags: ["finetune", "uncensored"] }))).toBe("Uncensored re-upload");
  expect(rowWarning(row("x", { flags: ["instruct"] }))).toBeNull();
});

describe("deviceOf", () => {
  const local = (name: string, over: Partial<LocalModel>) =>
    ({ id: name, name, source: "lmstudio", kind: "chat", inEngine: false, problem: null, ...over }) as LocalModel;
  const scan = {
    folders: [],
    models: [
      local("Qwen3-8B-Q4_K_M", { source: "engine", inEngine: true }),
      local("gemma3", { source: "ollama" }),
      local("phi4:latest", { source: "ollama" }),
      local("mistral-Q4_K_M", {}),
      local("mlx-model", { problem: "MLX weights" }),
      local("bge-small", { kind: "embedding" }),
    ],
  } as unknown as LocalScan;
  const models = [{ name: "gemma3:latest", backendId: "ollama" }] as ModelEntry[];

  it("lists each model once, by what can be done with it", () => {
    const device = deviceOf(models, scan);
    // phi4 is on disk but Ollama isn't serving it.
    expect(device.found.map((m) => m.name)).toEqual(["phi4:latest", "mistral-Q4_K_M"]);
    expect(device.blocked.map((m) => m.name)).toEqual(["mlx-model"]);
  });
});

it("names a source it has never heard of", () => {
  expect(sourceLabel("something-new")).toBe("On disk");
});
