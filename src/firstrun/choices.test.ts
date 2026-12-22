import { describe, expect, it } from "vitest";
import { helloPrompt, choiceDetail, offer, sentenceList, toMemory, type OfferInput } from "./choices";
import { FOUND } from "./preview";
import { startersFor } from "./starters";
import type { ModelEntry } from "../api";

const GB = 1024 ** 3;
const entry = (backendId: string, name: string, size = 12 * GB) =>
  ({ key: `${backendId}::${name}`, name, backendId, backendName: backendId, size, parameterSize: "20B", quantization: null }) as ModelEntry;
const base: OfferInput = { scan: FOUND, entries: [], ramBytes: 48 * GB, freeBytes: 400 * GB, interests: [], engine: true };

describe("offer", () => {
  it("puts models already here first, biggest that fits on top", () => {
    const o = offer(base);
    expect(o.here.map((c) => c.label)).toEqual(["qwen3-coder:30b", "gemma-3-12b-it-Q4_K_M", "llama3.2:3b"]);
    expect(o.pick?.label).toBe("qwen3-coder:30b");
    expect(o.cannot.map((c) => c.name)).toEqual(["gpt-oss:20b", "Qwen3-30B-A3B-4bit"]);
  });

  it("doesn't start with one that is a tight fit", () => {
    const o = offer({ ...base, ramBytes: 16 * GB });
    expect(o.pick?.label).toBe("gemma-3-12b-it-Q4_K_M");
    const coder = o.here.find((c) => c.label === "qwen3-coder:30b")!;
    expect(choiceDetail(coder, null)).toContain("tight fit");
  });

  it("uses a running server for what the engine can't run, once each", () => {
    const o = offer({ ...base, entries: [entry("ollama", "gpt-oss:20b"), entry("ollama", "llama3.2:3b"), entry("omlx", "mlx-community/Qwen3-30B-A3B-4bit"), entry("ollama", "nomic-embed-text:latest"), entry("engine", "x")] });
    expect(o.cannot).toEqual([]);
    expect(o.here.map((c) => c.type + ":" + c.label).sort()).toEqual([
      "found:gemma-3-12b-it-Q4_K_M",
      "found:llama3.2:3b",
      "found:qwen3-coder:30b",
      "server:gpt-oss:20b",
      "server:mlx-community/Qwen3-30B-A3B-4bit",
    ]);
  });

  it("recommends a download on an empty Mac, and says when there's no room", () => {
    const empty = { ...base, scan: { models: [], folders: [] } };
    expect(offer(empty).pick).toMatchObject({ type: "download", label: "Qwen3 Coder 30B" });
    const full = offer({ ...empty, freeBytes: 14 * GB });
    expect(full.downloads[0]).toMatchObject({ noRoom: true });
    expect(full.pick?.label).toBe("gpt-oss 20B");
    expect(offer({ ...empty, freeBytes: GB }).pick).toBeNull();
  });

  it("puts a coding model first for people here to code", () => {
    const empty = { ...base, scan: null, ramBytes: 128 * GB };
    expect(offer(empty).downloads[0].label).toBe("gpt-oss 120B");
    expect(offer({ ...empty, interests: ["code"] }).downloads[0].label).toBe("Qwen3 Coder 30B");
  });

  it("offers no engine models in a build without the engine", () => {
    const o = offer({ ...base, engine: false, entries: [entry("ollama", "llama3.2:3b", 2 * GB)] });
    expect(o.here.map((c) => c.type)).toEqual(["server"]);
    expect(o.downloads).toEqual([]);
  });
});

describe("the interview", () => {
  const before = { name: "", aboutYou: "", style: "", useMemories: true, suggest: true };
  const about = { name: " Dana ", interests: ["code", "writing"] as const, experience: "new" as const, note: "I teach biology.", answers: "short" as const };

  it("becomes memory settings, in plain sentences", () => {
    const m = toMemory(before, { ...about, interests: [...about.interests] });
    expect(m.name).toBe("Dana");
    expect(m.aboutYou.split("\n")).toEqual([
      "I use Outrein mostly for writing and code.",
      "I'm new to running models on my own computer, so explain terms as they come up.",
      "I teach biology.",
    ]);
    expect(m.style).toBe("Keep answers short and direct.");
  });

  it("keeps what was there, and adds nothing twice", () => {
    const had = { ...before, aboutYou: "I live by the sea.\nI teach biology.", style: "Use British spelling.", useMemories: false };
    const m = toMemory(had, { name: "Dana", interests: ["looking"], experience: null, note: "I teach biology.", answers: null });
    expect(m).toEqual({ ...had, name: "Dana" });
  });

  it("shapes the hello and the starters", () => {
    expect(helloPrompt("Dana", ["code"])).toContain("Say hello to Dana");
    expect(helloPrompt("", [])).not.toContain("help with");
    expect(startersFor(["planning"])[0].for).toContain("planning");
    expect(startersFor([])).toHaveLength(4);
    expect(sentenceList(["a", "b", "c"])).toBe("a, b and c");
  });
});
