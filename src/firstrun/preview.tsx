/** The first run with a made-up Mac, for the preview. `?step=2` opens on a step; `#welcome-empty` is a Mac with no models. */
import { coming, HERE, MISSING, SOURCES } from "../listen.fixture";
import { listenModels } from "../ui/listenModels";
import type { LocalModel, LocalScan, ModelEntry } from "../api";
import { FirstRun, type FirstRunApi } from "./FirstRun";

const GB = 1024 ** 3;

const model = (m: Partial<LocalModel> & Pick<LocalModel, "name" | "source" | "sizeBytes">): LocalModel => ({
  id: `${m.source}:${m.name}`,
  format: "gguf",
  kind: "chat",
  path: `/Users/you/${m.name}`,
  files: [`/Users/you/${m.name}`],
  quant: "Q4_K_M",
  arch: "qwen3",
  repo: null,
  inEngine: false,
  engineName: null,
  problem: null,
  ...m,
});

const folders = (found: Partial<Record<string, number>>): LocalScan["folders"] =>
  (
    [
      ["engine", "/Users/you/Library/Application Support/com.outrein.app/llm/models"],
      ["ollama", "/Users/you/.ollama/models"],
      ["lmstudio", "/Users/you/.lmstudio/models"],
      ["omlx", "/Users/you/.omlx/models"],
      ["huggingface", "/Users/you/.cache/huggingface/hub"],
      ["llamacpp", "/Users/you/Library/Caches/llama.cpp"],
      ["jan", "/Users/you/Library/Application Support/Jan/data/llamacpp/models"],
      ["gpt4all", "/Users/you/Library/Application Support/nomic.ai/GPT4All"],
    ] as const
  ).map(([source, path]) => ({ source, path, found: source in found, count: found[source] ?? 0 }));

export const FOUND: LocalScan = {
  models: [
    model({ name: "qwen3-coder:30b", source: "ollama", sizeBytes: 18.6 * GB, arch: "qwen3moe" }),
    model({ name: "llama3.2:3b", source: "ollama", sizeBytes: 2 * GB, arch: "llama" }),
    model({ name: "gemma-3-12b-it-Q4_K_M", source: "lmstudio", sizeBytes: 7.6 * GB, arch: "gemma3" }),
    model({ name: "gpt-oss:20b", source: "ollama", sizeBytes: 12.8 * GB, arch: "gptoss", problem: "Ollama stores this one in its own way, so it runs in Ollama only." }),
    model({ name: "Qwen3-30B-A3B-4bit", source: "omlx", sizeBytes: 16 * GB, format: "mlx", quant: "4-bit", problem: "It's in MLX format. oMLX or LM Studio can run it for Outrein." }),
    model({ name: "nomic-embed-text:latest", source: "ollama", sizeBytes: 0.3 * GB, kind: "embedding", problem: "It's an embedding model: it helps search text, and can't chat." }),
  ],
  folders: folders({ engine: 0, ollama: 4, lmstudio: 1, omlx: 1 }),
};

const entry = (name: string, size: number): ModelEntry => ({
  key: `ollama::${name}`,
  name,
  backendId: "ollama",
  backendName: "Ollama",
  size,
  parameterSize: "20B",
  quantization: "MXFP4",
  loaded: false,
  sizeVram: null,
  expiresAt: null,
  fit: null,
  family: null,
});

const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const HELLO = "Hello, Michael! It's lovely to meet you. I'm all warmed up and ready to help with your code and your writing. What are you working on today?";

const query = new URLSearchParams(window.location.search);

function fakeApi(empty: boolean): FirstRunApi {
  let stop: ((why: Error) => void) | null = null;
  return {
    engineStatus: async () => {
      await pause(250);
      return { available: true, problem: null, running: false, port: null, version: "b13581", modelsDir: "", models: [], context: 32768, lastError: null, logPath: "" };
    },
    machineFacts: async () => {
      await pause(400);
      return { chip: "Apple M4 Pro", memoryBytes: 48 * GB, osVersion: "macOS 26.6", freeBytes: 412 * GB };
    },
    scanLocalModels: async () => {
      await pause(900);
      return empty ? { models: [], folders: folders({}) } : FOUND;
    },
    setModelFolder: async () => FOUND,
    adoptLocalModel: async (id) => {
      await pause(600);
      return id.replace(/^\w+:/, "").replace(":", "-");
    },
    enginePartialBytes: async () => 0,
    // Holds at 42%, so a screenshot is the same each time.
    engineDownload: (req, onEvent) =>
      new Promise<string>((_, reject) => {
        stop = reject;
        const total = 17.3 * GB;
        onEvent({ event: "progress", data: { file: req.files[0], done: total * 0.42, total, bytesPerSec: 48_000_000 } });
      }),
    engineCancelDownload: async () => stop?.(new Error("Download stopped. Start it again to pick up where it left off.")),
    getMemorySettings: async () => ({ name: "", aboutYou: "", style: "", useMemories: true, suggest: true }),
    saveMemorySettings: async (s) => s,
    quickAsk: async (_id, _model, _messages, onEvent) => {
      await pause(700);
      for (const text of HELLO.match(/\S+\s*/g)!) {
        await pause(24);
        onEvent({ event: "delta", data: { text } });
      }
      onEvent({ event: "done" });
    },
    cancelQuickAsk: async () => {},
    listenSources: async () => ({ ...SOURCES, models: listenModels.get() ?? (query.has("calls-here") ? HERE : MISSING) }),
    // Holds partway, like the model above.
    listenGetModels: async () => listenModels.set(coming(431e6)),
    listenStopModels: async () => listenModels.set({ ...coming(431e6), running: false }),
  };
}

const APIS = { found: fakeApi(false), empty: fakeApi(true) };

export function FirstRunPreview({ empty }: { empty: boolean }) {
  return (
    <FirstRun
      io={empty ? APIS.empty : APIS.found}
      models={empty ? [] : [entry("gpt-oss:20b", 12.8 * GB)]}
      loading={false}
      reachable={empty ? [] : ["Ollama"]}
      initialStep={Number(query.get("step") ?? 0)}
      pickFolder={async () => "/Volumes/Models"}
      onRefresh={() => {}}
      onUseModel={() => {}}
      onStart={() => {}}
      onBrowse={() => {}}
      onOpenSettings={() => {}}
    />
  );
}
