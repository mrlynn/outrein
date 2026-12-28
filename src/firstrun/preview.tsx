/** The first run with a made-up Mac, for the preview. */
import { engineDownload } from "../ui/engineDownload";
import { listenModels } from "../ui/listenModels";
import { coming, MISSING, SOURCES } from "../listen.fixture";
import type { FirstRunPlan, FoundServer, LocalModel, LocalScan, ModelEntry } from "../api";
import { FirstRun, type FirstRunApi } from "./FirstRun";
import { classifyFailure, type FailKind } from "./failures";
import { SetUpLater } from "./SetUpLater";
import { FirstChat } from "./FirstChat";
import { Box } from "@mui/material";
import { HomeView } from "../components/HomeView";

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

const PLAN_16: FirstRunPlan = {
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
      name: "gemma3:4b",
      label: "Gemma 3 4B",
      sizeBytes: 3.2 * GB,
      why: "Smaller, and it can read images.",
      gguf: { name: "gemma-3-4b-it-Q4_K_M", repo: "ggml-org/gemma-3-4b-it-GGUF", files: ["gemma-3-4b-it-Q4_K_M.gguf", "mmproj-model-f16.gguf"], sizeBytes: 3.2 * GB },
      noRoom: false,
    },
    {
      name: "qwen3.5:4b",
      label: "Qwen3.5 4B",
      sizeBytes: 2.6 * GB,
      why: "A lighter fit for this Mac.",
      gguf: { name: "Qwen3.5-4B-Q4_K_M", repo: "unsloth/Qwen3.5-4B-GGUF", files: ["Qwen3.5-4B-Q4_K_M.gguf"], sizeBytes: 2.6 * GB },
      noRoom: false,
    },
  ],
  reason: "Your Mac has 16 GB of unified memory, so this model runs well and leaves room for your other apps.",
};

const PLAN_48: FirstRunPlan = {
  ...PLAN_16,
  chip: "Apple M4 Pro",
  memoryBytes: 48 * GB,
  freeBytes: 412 * GB,
  pick: {
    name: "qwen3-coder:30b",
    label: "Qwen3 Coder 30B",
    sizeBytes: 17.3 * GB,
    why: "Your Mac has 48 GB of unified memory, so Qwen3 Coder 30B fits well and still leaves room for your other apps.",
    gguf: { name: "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M", repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF", files: ["Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf"], sizeBytes: 17.3 * GB },
    noRoom: false,
  },
  others: [
    {
      name: "gpt-oss:20b",
      label: "gpt-oss 20B",
      sizeBytes: 11.3 * GB,
      why: "A good all-rounder.",
      gguf: { name: "gpt-oss-20b-MXFP4", repo: "ggml-org/gpt-oss-20b-GGUF", files: ["gpt-oss-20b-MXFP4.gguf"], sizeBytes: 11.3 * GB },
      noRoom: false,
    },
  ],
  reason: "Your Mac has 48 GB of unified memory, so Qwen3 Coder 30B fits well and still leaves room for your other apps.",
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
const query = new URLSearchParams(window.location.search);

const FAIL: Record<string, string> = {
  network: "Could not reach Hugging Face: dns error",
  disk: "Needs 5.0 GB free to download x; this Mac has 1.0 GB free.",
  interrupted: "Download stopped. Start it again to pick up where it left off.",
  engine: "The engine failed to start",
};

function fakeApi(empty: boolean, fail?: string, engineDown?: boolean): FirstRunApi {
  let stop: ((why: Error) => void) | null = null;
  const plan = empty ? PLAN_16 : PLAN_48;
  return {
    engineStatus: async () => {
      await pause(120);
      if (engineDown) return { available: false, problem: "The engine failed to start", running: false, port: null, version: null, modelsDir: "", models: [], context: 32768, lastError: "The engine failed to start", logPath: "" };
      return { available: true, problem: null, running: false, port: null, version: "b13581", modelsDir: "", models: [], context: 32768, lastError: null, logPath: "" };
    },
    machineFacts: async () => {
      await pause(80);
      return { chip: plan.chip, memoryBytes: plan.memoryBytes, osVersion: "macOS 26.6", freeBytes: fail === "disk" ? 1 * GB : plan.freeBytes };
    },
    firstRunPlan: async () => {
      await pause(80);
      if (fail === "disk") return { ...plan, pick: plan.pick ? { ...plan.pick, noRoom: true } : null, freeBytes: 1 * GB };
      return plan;
    },
    detectLocalServers: async () => {
      await pause(80);
      if (empty) return [] as FoundServer[];
      return [{ id: "ollama", name: "Ollama", url: "http://127.0.0.1:11434", models: ["gpt-oss:20b"] }];
    },
    scanLocalModels: async () => {
      await pause(120);
      return empty ? { models: [], folders: folders({}) } : FOUND;
    },
    adoptLocalModel: async (id) => {
      await pause(200);
      return id.replace(/^\w+:/, "").replace(":", "-");
    },
    enginePartialBytes: async () => (fail === "interrupted" ? 1.8 * GB : 0),
    engineDownload: (req, onEvent) =>
      new Promise<string>((_, reject) => {
        stop = reject;
        if (fail && FAIL[fail]) {
          reject(new Error(FAIL[fail]));
          return;
        }
        const sizes: Record<string, number> = {
          "Qwen3.5-9B-Q4_K_M": 5.3 * GB,
          "gemma-3-4b-it-Q4_K_M": 3.2 * GB,
          "Qwen3.5-4B-Q4_K_M": 2.6 * GB,
          "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M": 17.3 * GB,
          "gpt-oss-20b-MXFP4": 11.3 * GB,
        };
        const total = sizes[req.name] ?? plan.pick?.sizeBytes ?? 5.3 * GB;
        onEvent({ event: "progress", data: { file: req.files[0], done: total * 0.42, total, bytesPerSec: 48_000_000 } });
      }),
    engineCancelDownload: async () => stop?.(new Error("Download stopped. Start it again to pick up where it left off.")),
    engineRestart: async () => {},
    quickAsk: async (_id, _model, _messages, onEvent) => {
      onEvent({ event: "delta", data: { text: "Hi" } });
      onEvent({ event: "done" });
    },
    cancelQuickAsk: async () => {},
    listenSources: async () => ({ ...SOURCES, models: MISSING }),
    listenGetModels: async () => listenModels.set(coming(431e6)),
    listenStopModels: async () => listenModels.set(MISSING),
  };
}

export type FirstRunScene =
  | "welcome"
  | "welcome-empty"
  | "welcome-auto"
  | "welcome-choose"
  | "welcome-download"
  | "welcome-fail-network"
  | "welcome-fail-disk"
  | "welcome-fail-interrupted"
  | "welcome-fail-engine"
  | "welcome-setup"
  | "welcome-chat";

export function FirstRunPreview({ scene }: { scene: FirstRunScene }) {
  if (scene === "welcome-setup" || scene === "welcome-chat") {
    engineDownload.reset();
    return (
      <Box sx={{ height: "100vh", display: "flex", flexDirection: "column", bgcolor: "var(--oh-content)" }}>
        <HomeView
          greeting="Where should we pick up?"
          composer={<Box sx={{ height: 56, borderRadius: "16px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }} />}
          after={
            <>
              {scene === "welcome-chat" && <FirstChat onPick={() => {}} />}
              {scene === "welcome-setup" && <SetUpLater done={{}} onPick={() => {}} />}
            </>
          }
        />
      </Box>
    );
  }
  const empty = scene !== "welcome";
  const fail = scene.startsWith("welcome-fail-") ? scene.slice("welcome-fail-".length) : undefined;
  const failKind = fail as FailKind | undefined;
  listenModels.set(null);
  return (
    <FirstRun
      io={fakeApi(empty || scene !== "welcome", fail, scene === "welcome-fail-engine")}
      models={scene === "welcome" ? [entry("gpt-oss:20b", 12.8 * GB)] : []}
      loading={false}
      reachable={scene === "welcome" ? ["Ollama"] : []}
      autoStart={scene === "welcome-auto"}
      initialStep={scene === "welcome-download" || fail ? 1 : Number(query.get("step") ?? 0)}
      preview={{
        choose: scene === "welcome-choose",
        fail: failKind && FAIL[failKind] ? classifyFailure(FAIL[failKind]) : undefined,
        paused: scene === "welcome-fail-interrupted",
      }}
      pickFolder={async () => "/Volumes/Models"}
      onRefresh={() => {}}
      onUseModel={() => {}}
      onStart={() => {}}
      onBrowse={() => {}}
      onOpenSettings={() => {}}
    />
  );
}
