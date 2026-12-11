import { useRef, useState } from "react";
import { Box } from "@mui/material";
import type { ExplorePage, ModelProfile, ProbeSession, RunSummary, SpecRow, TraceView } from "./api";
import { CompareView } from "./components/CompareView";
import { ExploreView } from "./components/ExploreView";
import { InspectorView } from "./components/InspectorView";
import { Sidebar, type Section } from "./components/Sidebar";
import { TestView } from "./components/TestView";

const EXPLAINERS = [
  {
    id: "quantization",
    title: "Quantization",
    body: "A model’s weights start as 16-bit numbers. Quantization stores each weight in fewer bits, such as 4, so the file and the memory it needs shrink. Q4_K_M is a common laptop default.",
  },
  {
    id: "context_window",
    title: "Context window",
    body: "The context window is how many tokens the model can see at once: the system prompt, the conversation, tool results, and the reply it is writing.",
  },
  {
    id: "chat_template",
    title: "Chat template",
    body: "The template is the markup a chat model was trained on. The harness sends messages; the model server wraps them before the model sees them.",
  },
  {
    id: "tool_calling",
    title: "Tool calling",
    body: "Tool calling is how a model asks the harness to read a file or run a command. Native calls use a schema. Prompt calls are read out of the reply.",
  },
  {
    id: "agent_loop",
    title: "The agent loop",
    body: "The harness sends the prompt and the tool list, the model replies, and if that reply asks for a tool the harness runs it and sends the result back.",
  },
];

const PAGE: ExplorePage = {
  installed: [
    {
      id: "ollama::qwen2.5:7b",
      source: "Ollama",
      name: "qwen2.5:7b",
      publisher: "Qwen",
      family: "qwen2",
      parameterLabel: "7.6B",
      quantization: "Q4_K_M",
      downloads: null,
      likes: null,
      fit: "fits",
      installed: true,
      pipeline: null,
      blurb: "Installed. About 4.7 GB. Fits the detected memory.",
    },
    {
      id: "ollama::llama3.1:8b",
      source: "Ollama",
      name: "llama3.1:8b",
      publisher: "Meta",
      family: "llama",
      parameterLabel: "8B",
      quantization: "Q4_K_M",
      downloads: null,
      likes: null,
      fit: "tight",
      installed: true,
      pipeline: null,
      blurb: "Installed. About 4.9 GB. Tight against the detected memory.",
    },
  ],
  hub: [
    {
      id: "hf:Qwen/Qwen2.5-7B-Instruct",
      source: "Hugging Face",
      name: "Qwen2.5-7B-Instruct",
      publisher: "Qwen",
      family: "qwen2",
      parameterLabel: "7.6B",
      quantization: "Q4_K_M",
      downloads: 2400000,
      likes: 1800,
      fit: "fits",
      installed: false,
      pipeline: "text-generation",
      blurb: "Instruct model. 2.4M downloads.",
    },
  ],
  hubError: null,
  hubFromCache: false,
  explainers: EXPLAINERS,
  detectedVramGb: 8,
};

const DETAIL: ModelProfile = {
  id: "hf:Qwen/Qwen2.5-7B-Instruct",
  source: "Hugging Face",
  name: "Qwen2.5-7B-Instruct",
  publisher: "Qwen",
  family: "qwen2",
  architecture: "qwen2",
  parameterCount: 7615616512,
  parameterLabel: "7.6B",
  contextLength: 32768,
  quantization: "Q4_K_M",
  quantizationNote: "Q4_K_M keeps most weights in 4 bits. It is the usual balance of size and quality for a laptop.",
  license: "apache-2.0",
  chatTemplate: "<|im_start|>system\n{{ system }}<|im_end|>",
  toolCalling: "native",
  toolCallingNote: "The card says this model was trained to call tools.",
  vramBytes: 4_700_000_000,
  fit: "fits",
  fitNote: "Estimated weights only. The context cache is extra, and it grows with the window.",
  benchmarks: [
    { name: "MMLU", score: "74.2", source: "Model card README (Qwen/Qwen2.5-7B-Instruct)", excerpt: "MMLU 74.2" },
    { name: "HumanEval", score: "57.9", source: "Model card README (Qwen/Qwen2.5-7B-Instruct)", excerpt: "HumanEval 57.9" },
    { name: "GSM8K", score: "85.4", source: "Model card README (Qwen/Qwen2.5-7B-Instruct)", excerpt: "GSM8K 85.4" },
  ],
  links: [{ label: "Hugging Face", url: "https://huggingface.co/Qwen/Qwen2.5-7B-Instruct" }],
  summary: "Qwen2.5-7B-Instruct is a 7.6B Qwen2 model with a 32,768 token window, released under Apache 2.0. The Q4_K_M weights look like they fit this machine.",
  modelfile: null,
  parameters: null,
  gguf: [
    { filename: "qwen2.5-7b-instruct-q4_k_m.gguf", size: 4_700_000_000, quant: "Q4_K_M" },
    { filename: "qwen2.5-7b-instruct-q8_0.gguf", size: 8_100_000_000, quant: "Q8_0" },
  ],
  downloads: 2400000,
  likes: 1800,
  baseModel: "Qwen/Qwen2.5-7B",
  tags: ["text-generation", "conversational"],
  pullName: "hf.co/Qwen/Qwen2.5-7B-Instruct:Q4_K_M",
  installed: false,
  readmeExcerpt: null,
  pipeline: "text-generation",
  cached: false,
  explainers: EXPLAINERS,
};

const SPECS: SpecRow[] = [
  { key: "params", label: "Parameters", values: ["7.6B", "8B"], differs: true },
  { key: "context", label: "Context", values: ["32,768", "131,072"], differs: true },
  { key: "quant", label: "Quantization", values: ["Q4_K_M", "Q4_K_M"], differs: false },
  { key: "tools", label: "Tool calling", values: ["Native", "Native"], differs: false },
  { key: "license", label: "License", values: ["Apache 2.0", "Llama 3.1"], differs: true },
  { key: "fit", label: "VRAM fit", values: ["Fits", "Tight"], differs: true },
];

const PROBES = [
  { id: "tools.weather", title: "Weather tool", category: "tool_calling", categoryLabel: "Tool calling", blurb: "Calls the weather tool.", source: "built-in" },
  { id: "instruct.exact", title: "Exact phrase", category: "instruction_following", categoryLabel: "Instruction following", blurb: "Repeats a phrase.", source: "built-in" },
  { id: "reason.product", title: "Product", category: "reasoning", categoryLabel: "Reasoning", blurb: "A small product.", source: "built-in" },
  { id: "code.add", title: "Add function", category: "coding", categoryLabel: "Coding", blurb: "Python that is checked.", source: "built-in" },
  { id: "context.needle", title: "Needle", category: "long_context", categoryLabel: "Long context", blurb: "A fact buried in filler.", source: "built-in" },
  { id: "latency.pong", title: "Ping", category: "latency", categoryLabel: "Latency", blurb: "Time to first answer.", source: "built-in" },
];

const STEPS = [
  { kind: "request", title: "Request", body: "system: You are a careful assistant.\nuser: What is 17 × 23?", atMs: 0, durationMs: null },
  { kind: "model", title: "Model reply", body: "17 × 23 = 391", atMs: 840, durationMs: 840 },
];

const SESSION: ProbeSession = {
  id: "preview-session",
  title: "6 probes · 2 models",
  models: ["ollama::qwen2.5:7b", "ollama::llama3.1:8b"],
  createdAt: "2026-12-11T08:00:00Z",
  results: [
    result("tools.weather", "Weather tool", "tool_calling", "ollama::qwen2.5:7b", 1, true, 620, 42),
    result("tools.weather", "Weather tool", "tool_calling", "ollama::llama3.1:8b", 0.5, false, 910, 28),
    result("instruct.exact", "Exact phrase", "instruction_following", "ollama::qwen2.5:7b", 1, true, 410, 51),
    result("instruct.exact", "Exact phrase", "instruction_following", "ollama::llama3.1:8b", 1, true, 530, 36),
    result("reason.product", "Product", "reasoning", "ollama::qwen2.5:7b", 1, true, 700, 39),
    result("reason.product", "Product", "reasoning", "ollama::llama3.1:8b", 0, false, 880, 24),
    result("code.add", "Add function", "coding", "ollama::qwen2.5:7b", 1, true, 1200, 33),
    result("code.add", "Add function", "coding", "ollama::llama3.1:8b", 1, true, 1500, 22),
  ],
};

function result(
  probeId: string,
  title: string,
  category: string,
  model: string,
  score: number,
  passed: boolean,
  latencyMs: number,
  tokensPerSecond: number,
): ProbeSession["results"][number] {
  return {
    id: `${probeId}-${model}`,
    probeId,
    title,
    category,
    model,
    score,
    passed,
    latencyMs,
    tokensPerSecond,
    output: passed ? "391" : "I think it is 381.",
    detail: passed ? "Matched the expected value." : "The number was not 391.",
    error: null,
    traceId: "trace",
    steps: STEPS,
  };
}

const TRACE: TraceView = {
  id: "trace-preview",
  conversationId: "chat-1",
  source: "chat",
  title: "What is 17 × 23?",
  model: "qwen2.5:7b",
  createdAt: "2026-12-11T08:00:00Z",
  origin: "recorded",
  steps: [
    { kind: "system", title: "System prompt", body: "You are a careful assistant. Use tools when they help.", atMs: 0, durationMs: null },
    { kind: "tools", title: "Tool schemas", body: "get_weather(city: string)\nadd(a: number, b: number)", atMs: 2, durationMs: null },
    { kind: "template", title: "Rendered chat template", body: "<|im_start|>system\nYou are a careful assistant.<|im_end|>\n<|im_start|>user\nWhat is 17 × 23?<|im_end|>", atMs: 4, durationMs: null },
    { kind: "model", title: "Model turn", body: "<tool_call>{\"name\":\"add\",\"arguments\":{\"a\":17,\"b\":23}}</tool_call>", atMs: 640, durationMs: 630 },
    { kind: "tool", title: "Tool result", body: "391", atMs: 648, durationMs: 6 },
    { kind: "model", title: "Model turn", body: "17 × 23 is 391.", atMs: 1210, durationMs: 560 },
  ],
};

const RUNS: RunSummary[] = [
  { id: "chat-1", kind: "chat", title: "What is 17 × 23?", subtitle: "qwen2.5:7b", createdAt: "2026-12-11T08:00:00Z" },
  { id: "preview-session", kind: "probe", title: "6 probes · 2 models", subtitle: "8 results", createdAt: "2026-12-11T07:40:00Z" },
];

type Screen = "explore" | "detail" | "compare" | "test" | "runs";

function screenFromHash(): Screen {
  const hash = window.location.hash.replace("#", "");
  switch (hash) {
    case "detail":
    case "compare":
    case "test":
    case "runs":
    case "explore":
      return hash;
    default:
      return "explore";
  }
}

function sectionFor(screen: Screen): Section {
  switch (screen) {
    case "explore":
    case "detail":
      return "explore";
    case "compare":
      return "compare";
    case "test":
      return "test";
    case "runs":
      return "runs";
    default: {
      const unexpected: never = screen;
      return unexpected;
    }
  }
}

/** Browser preview of the learning screens, used for screenshots. It does not talk to a model server. */
export function PreviewApp() {
  const [screen, setScreen] = useState<Screen>(screenFromHash);
  const searchRef = useRef<HTMLInputElement>(null);
  return (
    <Box sx={{ display: "flex", height: "100vh", bgcolor: "var(--oh-content)" }}>
      <Box sx={{ width: 252, flexShrink: 0, borderRight: "0.5px solid var(--oh-separator)" }}>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          searchRef={searchRef}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={{ modelCount: 2, reachable: ["Ollama"], unreachable: [], loading: false }}
          section={sectionFor(screen)}
          onSection={(next) => {
            if (next === "chat") return;
            setScreen(next === "explore" ? "explore" : next);
          }}
        />
      </Box>
      <Box sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
        {screen === "explore" && <ExploreView onCompare={() => setScreen("compare")} fixturePage={PAGE} />}
        {screen === "detail" && (
          <ExploreView onCompare={() => setScreen("compare")} fixturePage={PAGE} fixtureDetail={DETAIL} startOnDetail />
        )}
        {screen === "compare" && (
          <CompareView
            group={null}
            models={[]}
            workspace={null}
            profileId={null}
            profileName={null}
            initialUseTools={false}
            onChooseWorkspace={() => {}}
            onCreated={() => {}}
            onActivity={() => {}}
            preview={{
              names: ["qwen2.5:7b", "llama3.1:8b"],
              rows: SPECS,
              replies: [
                "17 × 23 is 391.\n\nI checked that with the add tool.",
                "17 times 23 is 381, I believe. Let me know if you want the steps.",
              ],
            }}
          />
        )}
        {screen === "test" && <TestView models={[]} workspace={null} profile={null} useTools fixtureProbes={PROBES} fixtureSession={SESSION} onChooseWorkspace={() => {}} />}
        {screen === "runs" && <InspectorView onOpenChat={() => {}} fixtureRuns={RUNS} fixtureTrace={TRACE} />}
      </Box>
    </Box>
  );
}
