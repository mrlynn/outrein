import type { BoardRow, ExperimentCard, PackInfo } from "../api";

export const SIMILAR_NOTE =
  "Outputs can differ across hardware even at temperature 0 with a fixed seed. A match here is similar, not identical.";

export const SAMPLE_CARD: ExperimentCard = {
  schema: 1,
  id: "card-weather",
  kind: "probe",
  title: "Does it call the weather tool?",
  question: "Which model calls the weather tool with the city you named, and nothing else?",
  createdAt: "2026-12-11T08:00:00Z",
  dials: [
    { name: "Temperature", value: "0" },
    { name: "Seed", value: "7" },
    { name: "Think", value: "off" },
    { name: "Context", value: "4096" },
  ],
  verdict: "qwen2.5:7b passed. llama3.1:8b named the city in prose and never called the tool.",
  chart: [
    { label: "qwen2.5:7b", model: "ollama::qwen2.5:7b", value: 1 },
    { label: "llama3.1:8b", model: "ollama::llama3.1:8b", value: 0.5 },
  ],
  repro: {
    digest: "sha256:9f2c1a0bdeadbeefcafebabe",
    quantization: "Q4_K_M",
    harnessVariant: "probes",
    harnessOptions: { temperature: 0, think: false, numCtx: 4096 },
    packName: "Built-in suite",
    packVersion: "1.0.0",
    probeName: "tools.weather",
    ollamaVersion: "0.5.4",
    chip: "Apple M3",
    memoryBytes: 16 * 1024 * 1024 * 1024,
    memoryLabel: "16 GB",
    osVersion: "macOS 15.2",
  },
  models: [
    { model: "ollama::qwen2.5:7b", digest: "sha256:9f2c1a0bdeadbeefcafebabe", quantization: "Q4_K_M" },
    { model: "ollama::llama3.1:8b", digest: "sha256:11aa22bb33cc44dd55ee66ff", quantization: "Q4_K_M" },
  ],
  points: [
    { probeId: "tools.weather", label: "Weather tool", model: "ollama::qwen2.5:7b", score: 1, passed: true },
    { probeId: "tools.weather", label: "Weather tool", model: "ollama::llama3.1:8b", score: 0.5, passed: false },
  ],
  rerun: {
    kind: "probes",
    probeIds: ["tools.weather"],
    models: ["ollama::qwen2.5:7b", "ollama::llama3.1:8b"],
  },
  note: SIMILAR_NOTE,
};

export const LIBRARY_CARDS = [
  {
    id: SAMPLE_CARD.id,
    kind: SAMPLE_CARD.kind,
    title: SAMPLE_CARD.title,
    question: SAMPLE_CARD.question,
    verdict: SAMPLE_CARD.verdict,
    createdAt: SAMPLE_CARD.createdAt,
  },
  {
    id: "card-lab",
    kind: "lab" as const,
    title: "Temperature 0 versus 0.8",
    question: "Does a warmer temperature change the weather-tool pass rate?",
    verdict: "Within the noise. The gap is not large enough to attribute to temperature.",
    createdAt: "2026-12-10T18:00:00Z",
  },
  {
    id: "card-bake",
    kind: "bakeoff" as const,
    title: "Write out.txt",
    question: "Which model writes the file the verify command expects?",
    verdict: "qwen2.5:7b verified. llama3.1:8b wrote the wrong line.",
    createdAt: "2026-12-09T12:00:00Z",
  },
];

export const SAMPLE_PACKS: PackInfo[] = [
  {
    id: "builtin",
    name: "Built-in suite",
    version: "1.0.0",
    author: "OpenHarness",
    source: "built-in",
    path: null,
    gitUrl: null,
    enabled: true,
    probeCount: 11,
    builtin: true,
    categories: [
      { id: "tool_calling", teaches: "Whether the model calls the tool you named, with the arguments you named." },
      { id: "instruction_following", teaches: "Whether the reply is exactly the words you asked for." },
    ],
    probes: [
      { id: "tools.weather", teaches: "Call the weather tool with the city in the prompt." },
      { id: "instruct.exact", teaches: "Repeat a phrase and add nothing." },
    ],
  },
  {
    id: "classroom",
    name: "Classroom prompts",
    version: "0.3.0",
    author: "Ada",
    source: "git",
    path: "/Users/ada/Library/Application Support/dev.openharness.app/packs/classroom",
    gitUrl: "https://example.com/classroom-probes.git",
    enabled: false,
    probeCount: 4,
    builtin: false,
    categories: [{ id: "reasoning", teaches: "Short arithmetic the reply should state as a number." }],
    probes: [{ id: "reason.product", teaches: "17 times 23 is 391." }],
  },
];

export const SAMPLE_BOARD: BoardRow[] = [
  {
    model: "qwen2.5:7b",
    quant: "Q4_K_M",
    tokensPerSecond: 42.4,
    ttftMs: 180,
    memoryBytes: 4_700_000_000,
    probeScore: 0.91,
    runs: 12,
    lastRun: "2026-12-11T08:00:00Z",
    fits: true,
  },
  {
    model: "llama3.1:8b",
    quant: "Q4_K_M",
    tokensPerSecond: 28.1,
    ttftMs: 240,
    memoryBytes: 5_100_000_000,
    probeScore: 0.62,
    runs: 12,
    lastRun: "2026-12-11T07:40:00Z",
    fits: true,
  },
  {
    model: "mistral:7b",
    quant: "Q8_0",
    tokensPerSecond: 11.2,
    ttftMs: 910,
    memoryBytes: 9_200_000_000,
    probeScore: 0.88,
    runs: 6,
    lastRun: "2026-12-08T15:00:00Z",
    fits: false,
  },
  {
    model: "phi3:mini",
    quant: "unknown",
    tokensPerSecond: null,
    ttftMs: null,
    memoryBytes: null,
    probeScore: 0.4,
    runs: 2,
    lastRun: "2026-11-02T09:00:00Z",
    fits: false,
  },
];
