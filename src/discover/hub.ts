import type { Capability, HubRow, LocalModel, LocalScan, LocalSource, ModelEntry } from "../api";
import { releaseAge } from "./releases";

export interface HubFilters {
  /** Leave out models that need more memory than this Mac has. */
  fits: boolean;
  /** Every one of these must be there. */
  capabilities: Capability[];
}

/** The rows to show, and how many the memory filter alone is holding back. */
export function filterRows(rows: HubRow[], filters: HubFilters): { shown: HubRow[]; tooBig: number } {
  const able = rows.filter((r) => filters.capabilities.every((c) => r.capabilities.includes(c)));
  const tooBig = able.filter((r) => r.tooBig).length;
  return { shown: filters.fits ? able.filter((r) => !r.tooBig) : able, tooBig };
}

/** "unsloth · 3 days ago". */
export function rowMeta(row: HubRow, now?: number): string {
  return [row.publisher, row.createdAt ? releaseAge(row.createdAt, now) : null].filter(Boolean).join(" · ");
}

/** The mark a row carries when a person should know before downloading. */
export function rowWarning(row: HubRow): string | null {
  if (row.flags.includes("uncensored")) return "Uncensored re-upload";
  if (row.flags.includes("merge")) return "Community merge";
  if (row.flags.includes("base")) return "Base model, not tuned for chat";
  return null;
}

const SOURCES: Record<LocalSource, string> = {
  engine: "Built-in",
  ollama: "Ollama",
  lmstudio: "LM Studio",
  omlx: "oMLX",
  huggingface: "Hugging Face cache",
  llamacpp: "llama.cpp",
  jan: "Jan",
  gpt4all: "GPT4All",
  folder: "Your folder",
};

export function sourceLabel(source: string): string {
  return SOURCES[source as LocalSource] ?? "On disk";
}

const untagged = (name: string) => name.toLowerCase().replace(/:latest$/, "");

export interface Device {
  /** Models a connected server or the built-in engine can chat with now. */
  ready: ModelEntry[];
  /** On disk, and one click from running in the built-in engine. */
  found: LocalModel[];
  /** On disk, but the built-in engine can't run them. */
  blocked: LocalModel[];
}

/** Sorts what the servers list and what the scan found, so each model shows once. */
export function deviceOf(models: ModelEntry[], scan: LocalScan | null): Device {
  const ollama = new Set(models.filter((m) => m.backendId === "ollama").map((m) => untagged(m.name)));
  const rest = (scan?.models ?? []).filter(
    (m) => m.kind === "chat" && !m.inEngine && !(m.source === "ollama" && ollama.has(untagged(m.name))),
  );
  return {
    ready: models,
    found: rest.filter((m) => !m.problem),
    blocked: rest.filter((m) => m.problem),
  };
}

/** Bytes on disk, counting a file once when a server and the scan both list it. */
export function deviceBytes(models: ModelEntry[], scan: LocalScan | null): number {
  if (scan) return scan.models.reduce((sum, m) => sum + m.sizeBytes, 0);
  return models.reduce((sum, m) => sum + m.size, 0);
}
