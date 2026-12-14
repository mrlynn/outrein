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
}

const GB = 1024 ** 3;

const TIERS: { minRam: number; pick: Recommendation; also: Recommendation[] }[] = [
  {
    minRam: 96 * GB,
    pick: { name: "gpt-oss:120b", label: "gpt-oss 120B", sizeBytes: 65 * GB, why: "The strongest open model this Mac can hold, good at tools and reasoning." },
    also: [{ name: "qwen3-coder:30b", label: "Qwen3 Coder 30B", sizeBytes: 19 * GB, why: "Fast for code and agent work." }],
  },
  {
    minRam: 40 * GB,
    pick: { name: "qwen3-coder:30b", label: "Qwen3 Coder 30B", sizeBytes: 19 * GB, why: "Fast for its size, strong at code and tool calls." },
    also: [{ name: "gpt-oss:20b", label: "gpt-oss 20B", sizeBytes: 14 * GB, why: "A good all-rounder with reasoning." }],
  },
  {
    minRam: 20 * GB,
    pick: { name: "gpt-oss:20b", label: "gpt-oss 20B", sizeBytes: 14 * GB, why: "A good all-rounder with reasoning and reliable tool calls." },
    also: [{ name: "qwen3:14b", label: "Qwen3 14B", sizeBytes: 9.3 * GB, why: "Lighter, leaves more memory for other apps." }],
  },
  {
    minRam: 12 * GB,
    pick: { name: "qwen3:8b", label: "Qwen3 8B", sizeBytes: 5.2 * GB, why: "Fits comfortably and handles chat and tools well." },
    also: [{ name: "gemma3:4b", label: "Gemma 3 4B", sizeBytes: 3.3 * GB, why: "Smaller, and it can read images." }],
  },
  {
    minRam: 0,
    pick: { name: "qwen3:4b", label: "Qwen3 4B", sizeBytes: 2.5 * GB, why: "Small enough to leave room for your other apps." },
    also: [{ name: "gemma3:1b", label: "Gemma 3 1B", sizeBytes: 0.8 * GB, why: "Tiny and quick, for simple chat." }],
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
