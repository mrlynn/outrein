/**
 * A first model for this Mac, by its memory. The list is
 * src-tauri/llama/recommended.json, which the first run reads too. Every model
 * in it passed the starter gate on the built-in engine; see
 * docs/starter-models.md. The person can choose any other.
 */
import list from "../../src-tauri/llama/recommended.json";

export interface Recommendation {
  /** The Ollama pull name. */
  name: string;
  label: string;
  /** Download size from Ollama in bytes, roughly. */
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
  /** Download size in bytes. */
  sizeBytes: number;
}

const GB = 1024 ** 3;

/** The model to suggest first, and any others. Unknown memory gets the 16 GB pick. */
export function recommendModels(ramBytes: number | null): Recommendation[] {
  const ram = ramBytes ?? 16 * GB;
  const tier = list.tiers.find((t) => ram >= t.minGb * GB) ?? list.tiers[list.tiers.length - 1];
  return [tier.pick, ...tier.also].map((name) => {
    const m = list.models.find((x) => x.name === name)!;
    return { name, label: m.label, sizeBytes: m.ollamaBytes, why: m.note, gguf: { name: m.gguf, repo: m.repo, files: m.files, sizeBytes: m.bytes } };
  });
}

export function formatGB(bytes: number): string {
  const gb = bytes / GB;
  return gb >= 10 ? `${Math.round(gb)} GB` : `${gb.toFixed(1)} GB`;
}
