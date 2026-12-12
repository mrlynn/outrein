import type { ModelCard, ProbeSession } from "../api";
import { modelName } from "../api";

/** A duration a person can read. Sub-second times stay in tenths of a second. */
export function formatDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return "";
  const abs = Math.abs(ms);
  if (abs < 10_000) return `${(abs / 1000).toFixed(1)} s`;
  if (abs < 60_000) return `${Math.round(abs / 1000)} s`;
  const minutes = Math.floor(abs / 60_000);
  const seconds = Math.round((abs % 60_000) / 1000);
  return `${minutes}m ${seconds}s`;
}

/** "Today, 8:00 AM" for a timestamp, relative to `now`. */
export function formatWhen(iso: string, now = new Date()): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  const time = date.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const startOf = (value: Date) => {
    const copy = new Date(value);
    copy.setHours(0, 0, 0, 0);
    return copy.getTime();
  };
  const days = Math.round((startOf(now) - startOf(date)) / 86_400_000);
  if (days === 0) return `Today, ${time}`;
  if (days === 1) return `Yesterday, ${time}`;
  if (days > 1 && days < 7) {
    const weekday = date.toLocaleDateString(undefined, { weekday: "long" });
    return `${weekday}, ${time}`;
  }
  const day = date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  return `${day}, ${time}`;
}

/** Group label for a run list: Today, Yesterday, or a calendar day. */
export function dayGroup(iso: string, now = new Date()): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Earlier";
  const startOf = (value: Date) => {
    const copy = new Date(value);
    copy.setHours(0, 0, 0, 0);
    return copy.getTime();
  };
  const days = Math.round((startOf(now) - startOf(date)) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days > 1 && days < 7) return date.toLocaleDateString(undefined, { weekday: "long" });
  return date.toLocaleDateString(undefined, { month: "long", day: "numeric", year: "numeric" });
}

/**
 * Rough KV-cache size. About 8 KiB per token per billion parameters, which is
 * in the range of grouped-query attention at 16-bit K and V. The bar labels
 * this as an estimate.
 */
export function estimateKvBytes(parameterCount: number | null, contextTokens: number): number {
  const billions = (parameterCount && parameterCount > 0 ? parameterCount : 7_000_000_000) / 1_000_000_000;
  return Math.round(billions * 8 * 1024 * Math.max(0, contextTokens));
}

/** A laptop-sized guess: each probe on each model takes a few seconds to load and answer. */
export function estimateRunSeconds(probes: number, models: number): number {
  return Math.max(probes, 0) * Math.max(models, 0) * 12;
}

export function formatEstimate(seconds: number): string {
  if (seconds <= 0) return "Pick a model and a probe";
  if (seconds < 45) return "about half a minute";
  if (seconds < 90) return "about 1 minute";
  const minutes = Math.round(seconds / 60);
  return `about ${minutes} minutes`;
}

export function toolLabel(tool: string | null | undefined): string | null {
  switch (tool) {
    case "native":
      return "Native tools";
    case "prompt":
      return "Prompt tools";
    case null:
    case undefined:
    case "":
      return null;
    default:
      return "Tools not declared";
  }
}

/** Facts that tell two models apart. Size is shown separately, as a number. */
export function tileFacts(
  card: Pick<ModelCard, "contextLength" | "toolCalling" | "purpose" | "pipeline" | "blurb"> & Partial<Pick<ModelCard, "vision">>,
): string {
  const parts: string[] = [];
  if (card.contextLength) parts.push(`${card.contextLength.toLocaleString()} context`);
  const tools = toolLabel(card.toolCalling);
  if (tools) parts.push(tools);
  if (card.vision) parts.push("Reads images");
  const purpose = card.purpose?.trim() || (card.pipeline ? card.pipeline.replace(/-/g, " ") : "");
  if (purpose) parts.push(purpose);
  if (parts.length) return parts.join(" · ");
  return card.blurb;
}

export function sessionMeans(session: Pick<ProbeSession, "models" | "results">): { model: string; score: number; rate: number }[] {
  return session.models.map((model) => {
    const rows = session.results.filter((result) => result.model === model);
    const score = rows.reduce((sum, row) => sum + row.score, 0) / Math.max(rows.length, 1);
    const rates = rows.map((row) => row.tokensPerSecond).filter((rate): rate is number => rate != null);
    const rate = rates.length ? rates.reduce((sum, value) => sum + value, 0) / rates.length : 0;
    return { model, score, rate };
  });
}

export function winnerLine(session: Pick<ProbeSession, "models" | "results">): string | null {
  const means = sessionMeans(session).filter((row) => session.results.some((result) => result.model === row.model));
  if (!means.length) return null;
  const best = [...means].sort((a, b) => b.score - a.score || b.rate - a.rate)[0];
  const pct = Math.round(best.score * 100);
  return `${modelName(best.model)} leads, with a mean score of ${pct}.`;
}
