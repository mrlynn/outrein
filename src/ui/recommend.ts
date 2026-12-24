/**
 * A first model for this Mac, by its memory. Picked December 2026 from models
 * Ollama serves that call tools well; the person can choose any other.
 */

export interface Recommendation {
  /** The Ollama pull name. */
  name: string;
  label: string;
  /** Download size in bytes, roughly. */
  sizeBytes: number;
  why: string;
  /** The same model as GGUF files on Hugging Face, for the built-in engine. */
  gguf: GgufPick;
}

/** What engine_download fetches: files from a Hugging Face repo, and the engine's name for them. */
export interface GgufPick {
  name: string;
  repo: string;
  files: string[];
  /** Download size in bytes, roughly; the Hub's listing has the exact sizes. */
  sizeBytes: number;
}

/** GGUF builds checked against the Hub in December 2026: official or ggml-org where they exist. */
export const GGUF_PICKS = {
  "gpt-oss:120b": { name: "gpt-oss-120b-MXFP4", repo: "ggml-org/gpt-oss-120b-GGUF", files: ["gpt-oss-120b-MXFP4.gguf"], sizeBytes: 59 * 1024 ** 3 },
  "gpt-oss:20b": { name: "gpt-oss-20b-MXFP4", repo: "ggml-org/gpt-oss-20b-GGUF", files: ["gpt-oss-20b-MXFP4.gguf"], sizeBytes: 11.3 * 1024 ** 3 },
  "qwen3-coder:30b": {
    name: "Qwen3-Coder-30B-A3B-Instruct-Q4_K_M",
    repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF",
    files: ["Qwen3-Coder-30B-A3B-Instruct-Q4_K_M.gguf"],
    sizeBytes: 17.3 * 1024 ** 3,
  },
  "qwen3:14b": { name: "Qwen3-14B-Q4_K_M", repo: "Qwen/Qwen3-14B-GGUF", files: ["Qwen3-14B-Q4_K_M.gguf"], sizeBytes: 8.4 * 1024 ** 3 },
  "qwen3:8b": { name: "Qwen3-8B-Q4_K_M", repo: "Qwen/Qwen3-8B-GGUF", files: ["Qwen3-8B-Q4_K_M.gguf"], sizeBytes: 4.7 * 1024 ** 3 },
  "gemma3:4b": {
    name: "gemma-3-4b-it-Q4_K_M",
    repo: "ggml-org/gemma-3-4b-it-GGUF",
    files: ["gemma-3-4b-it-Q4_K_M.gguf", "mmproj-model-f16.gguf"],
    sizeBytes: 3.2 * 1024 ** 3,
  },
  "qwen3:4b": { name: "Qwen3-4B-Q4_K_M", repo: "Qwen/Qwen3-4B-GGUF", files: ["Qwen3-4B-Q4_K_M.gguf"], sizeBytes: 2.3 * 1024 ** 3 },
  "gemma3:1b": { name: "gemma-3-1b-it-Q4_K_M", repo: "ggml-org/gemma-3-1b-it-GGUF", files: ["gemma-3-1b-it-Q4_K_M.gguf"], sizeBytes: 0.8 * 1024 ** 3 },
} satisfies Record<string, GgufPick>;

const GB = 1024 ** 3;

const TIERS: { minRam: number; pick: Recommendation; also: Recommendation[] }[] = [
  {
    minRam: 96 * GB,
    pick: { name: "gpt-oss:120b", label: "gpt-oss 120B", sizeBytes: 65 * GB, why: "Your Mac has plenty of memory, so this larger model fits and still leaves room for your other apps.", gguf: GGUF_PICKS["gpt-oss:120b"] },
    also: [{ name: "qwen3-coder:30b", label: "Qwen3 Coder 30B", sizeBytes: 19 * GB, why: "Fast for code and agent work.", gguf: GGUF_PICKS["qwen3-coder:30b"] }],
  },
  {
    minRam: 40 * GB,
    pick: { name: "qwen3-coder:30b", label: "Qwen3 Coder 30B", sizeBytes: 19 * GB, why: "Your Mac has 40 GB or more, so this model fits well and leaves room for your other apps.", gguf: GGUF_PICKS["qwen3-coder:30b"] },
    also: [{ name: "gpt-oss:20b", label: "gpt-oss 20B", sizeBytes: 14 * GB, why: "A good all-rounder with reasoning.", gguf: GGUF_PICKS["gpt-oss:20b"] }],
  },
  {
    minRam: 20 * GB,
    pick: { name: "gpt-oss:20b", label: "gpt-oss 20B", sizeBytes: 14 * GB, why: "Your Mac has 20 GB or more, so this model fits well and leaves room for your other apps.", gguf: GGUF_PICKS["gpt-oss:20b"] },
    also: [{ name: "qwen3:14b", label: "Qwen3 14B", sizeBytes: 9.3 * GB, why: "Lighter, leaves more memory for other apps.", gguf: GGUF_PICKS["qwen3:14b"] }],
  },
  {
    minRam: 12 * GB,
    pick: { name: "qwen3:8b", label: "Qwen3 8B", sizeBytes: 5.2 * GB, why: "Your Mac has 16 GB, so this model runs well and leaves room for your other apps.", gguf: GGUF_PICKS["qwen3:8b"] },
    also: [{ name: "gemma3:4b", label: "Gemma 3 4B", sizeBytes: 3.3 * GB, why: "Smaller, and it can read images.", gguf: GGUF_PICKS["gemma3:4b"] }],
  },
  {
    minRam: 0,
    pick: { name: "qwen3:4b", label: "Qwen3 4B", sizeBytes: 2.5 * GB, why: "Your Mac has less memory, so this smaller model leaves room for your other apps.", gguf: GGUF_PICKS["qwen3:4b"] },
    also: [{ name: "gemma3:1b", label: "Gemma 3 1B", sizeBytes: 0.8 * GB, why: "Tiny and quick, for simple chat.", gguf: GGUF_PICKS["gemma3:1b"] }],
  },
];

/** The model to suggest first, and one or two others. Unknown memory gets the 16 GB pick. */
export function recommendModels(ramBytes: number | null): Recommendation[] {
  const ram = ramBytes ?? 16 * GB;
  const tier = TIERS.find((t) => ram >= t.minRam) ?? TIERS[TIERS.length - 1];
  return [tier.pick, ...tier.also];
}

export function formatGB(bytes: number): string {
  const gb = bytes / GB;
  return gb >= 10 ? `${Math.round(gb)} GB` : `${gb.toFixed(1)} GB`;
}
