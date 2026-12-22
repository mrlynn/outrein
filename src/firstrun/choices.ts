/**
 * What the first run offers: models already on this Mac that something here
 * can run, then downloads that fit its memory and what the person came to do.
 */
import type { LocalModel, LocalScan, LocalSource, MemorySettings, ModelEntry } from "../api";
import { formatGB, recommendModels, type Recommendation } from "../ui/recommend";

export type Interest = "writing" | "code" | "research" | "files" | "planning" | "looking";
export type Experience = "new" | "some" | "daily";
export type Answers = "short" | "balanced" | "teach";

export const INTERESTS: { id: Interest; label: string; phrase: string }[] = [
  { id: "writing", label: "Writing", phrase: "writing" },
  { id: "code", label: "Code", phrase: "code" },
  { id: "research", label: "Learning and research", phrase: "learning and research" },
  { id: "files", label: "Work on my files", phrase: "working on my files" },
  { id: "planning", label: "Planning and everyday things", phrase: "planning and everyday things" },
  { id: "looking", label: "Just looking around", phrase: "" },
];

export const EXPERIENCES: { id: Experience; label: string; line: string }[] = [
  { id: "new", label: "This is my first time", line: "I'm new to running models on my own computer, so explain terms as they come up." },
  { id: "some", label: "I've tried a few", line: "I've run a few models on my own computer." },
  { id: "daily", label: "All the time", line: "I run models on my own computer all the time, so skip the basics." },
];

export const ANSWERS: { id: Answers; label: string; note: string; style: string }[] = [
  { id: "short", label: "Short", note: "The answer, then stop.", style: "Keep answers short and direct." },
  { id: "balanced", label: "Balanced", note: "As long as the question needs.", style: "" },
  { id: "teach", label: "Teach me", note: "Show the reasoning and explain new words.", style: "Show your reasoning and explain new terms as you go." },
];

export const SOURCE_NAMES: Record<LocalSource, string> = {
  engine: "Outrein",
  ollama: "Ollama",
  lmstudio: "LM Studio",
  omlx: "oMLX",
  huggingface: "Hugging Face",
  llamacpp: "llama.cpp",
  jan: "Jan",
  gpt4all: "GPT4All",
  folder: "Your folder",
};

export const sourceName = (s: LocalSource) => SOURCE_NAMES[s] ?? "Your Mac";

/** Joins with commas and "and": a, b and c. */
export function sentenceList(items: string[]): string {
  if (items.length < 2) return items.join("");
  return `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

export type Choice =
  /** On this Mac; the built-in engine links it in. */
  | { type: "found"; id: string; label: string; sizeBytes: number; model: LocalModel; tight: boolean }
  /** On this Mac, in a server that is running. */
  | { type: "server"; id: string; label: string; sizeBytes: number; entry: ModelEntry; tight: boolean }
  | { type: "download"; id: string; label: string; sizeBytes: number; rec: Recommendation; noRoom: boolean };

export interface Offer {
  here: Choice[];
  downloads: Choice[];
  /** Chat models that are here but nothing running can use, with why. */
  cannot: { name: string; why: string }[];
  /** The one to select first. */
  pick: Choice | null;
}

const GB = 1024 ** 3;
const EMBEDDING = /embed|(^|[/-])(bge|gte|e5)-|minilm/i;

export interface OfferInput {
  scan: LocalScan | null;
  /** What the model servers list. */
  entries: ModelEntry[];
  ramBytes: number | null;
  freeBytes: number | null;
  interests: Interest[];
  engine: boolean;
}

export function offer({ scan, entries, ramBytes, freeBytes, interests, engine }: OfferInput): Offer {
  const ram = ramBytes ?? 16 * GB;
  // macOS and other apps need about a third of memory; the model's context needs some too.
  const tight = (size: number) => size * 1.15 > ram * 0.7;
  const servers = entries.filter((e) => e.backendId !== "engine" && !EMBEDDING.test(e.name));
  const here: Choice[] = [];
  const cannot: Offer["cannot"] = [];
  const covered = new Set<string>();
  for (const m of scan?.models ?? []) {
    if (m.kind !== "chat") {
      if (m.source === "ollama") covered.add(`ollama::${m.name}`);
      continue;
    }
    if (engine && (m.inEngine || !m.problem)) {
      covered.add(`ollama::${m.name}`);
      here.push({ type: "found", id: m.id, label: m.name, sizeBytes: m.sizeBytes, model: m, tight: tight(m.sizeBytes) });
    } else if (!servers.some((e) => sameModel(e, m))) {
      cannot.push({ name: m.name, why: m.problem ?? "This build of Outrein has no engine of its own to run it." });
    }
  }
  for (const e of servers) {
    if (covered.has(e.key)) continue;
    here.push({ type: "server", id: e.key, label: e.name, sizeBytes: e.size, entry: e, tight: tight(e.size) });
  }
  const code = interests.includes("code");
  const score = (c: Choice) => {
    const fits = c.type !== "download" && !c.tight;
    // Under a gigabyte is too small to use tools well.
    const useful = c.sizeBytes > GB;
    const coder = code && /cod(e|er)/i.test(c.label);
    return (fits ? 4 : 0) + (useful ? 2 : 0) + (coder ? 1 : 0);
  };
  here.sort((a, b) => score(b) - score(a) || b.sizeBytes - a.sizeBytes);

  const have = new Set(here.map((c) => (c.type === "found" ? c.model.engineName : null)));
  const recs = engine ? recommendModels(ramBytes).filter((r) => !have.has(r.gguf.name)) : [];
  if (code) recs.sort((a, b) => Number(/coder/i.test(b.label)) - Number(/coder/i.test(a.label)));
  const downloads: Choice[] = recs.map((rec) => ({
    type: "download",
    id: `get:${rec.gguf.name}`,
    label: rec.label,
    sizeBytes: rec.gguf.sizeBytes,
    rec,
    // The downloader keeps a gigabyte free, and asks for 5% to spare.
    noRoom: freeBytes !== null && freeBytes < rec.gguf.sizeBytes * 1.05 + GB,
  }));
  const good = here.find((c) => score(c) >= 6);
  const pick = good ?? downloads.find((c) => c.type === "download" && !c.noRoom) ?? here[0] ?? null;
  return { here, downloads, cannot, pick };
}

/** A server's entry for a model the scan found: by name, or by its last path part (`mlx-community/X`). */
function sameModel(e: ModelEntry, m: LocalModel): boolean {
  const last = (s: string) => s.split("/").pop()!.toLowerCase();
  if (m.source === "ollama") return e.key === `ollama::${m.name}`;
  return e.backendId !== "ollama" && last(e.name) === last(m.name);
}

/** One line under a choice. People who do this daily get the technical facts. */
export function choiceDetail(c: Choice, experience: Experience | null): string {
  const size = formatGB(c.sizeBytes);
  if (c.type === "download") return c.noRoom ? `Needs ${size}, more than this Mac has free.` : c.rec.why;
  const where = c.type === "found" ? (c.model.inEngine ? "Ready in Outrein" : `From ${sourceName(c.model.source)}`) : `Runs in ${c.entry.backendName}`;
  const facts = experience === "daily" ? (c.type === "found" ? [c.model.arch, c.model.quant] : [c.entry.parameterSize, c.entry.quantization]) : [];
  return [where, ...facts.filter(Boolean), c.tight ? "a tight fit in this Mac's memory" : null].filter(Boolean).join(" · ");
}

export interface About {
  name: string;
  interests: Interest[];
  experience: Experience | null;
  note: string;
  /** Null leaves the style as it was. */
  answers: Answers | null;
}

/** The interview as memory settings. `before` is what was saved when the first run opened, so saving twice adds nothing twice. */
export function toMemory(before: MemorySettings, a: About): MemorySettings {
  const uses = INTERESTS.filter((i) => a.interests.includes(i.id) && i.phrase).map((i) => i.phrase);
  const lines = [
    uses.length ? `I use Outrein mostly for ${sentenceList(uses)}.` : null,
    EXPERIENCES.find((e) => e.id === a.experience)?.line,
    a.note.trim() || null,
  ].filter((l): l is string => !!l && !before.aboutYou.includes(l));
  return {
    ...before,
    name: a.name.trim(),
    aboutYou: [before.aboutYou.trim(), ...lines].filter(Boolean).join("\n"),
    style: a.answers ? ANSWERS.find((x) => x.id === a.answers)!.style : before.style,
  };
}

/** What the model is asked to say first. */
export function helloPrompt(name: string, interests: Interest[]): string {
  const uses = INTERESTS.filter((i) => interests.includes(i.id) && i.phrase).map((i) => i.phrase);
  return `Say hello to ${name.trim() || "me"} in one or two short, warm sentences. This is our first chat${
    uses.length ? `, and I'd like help with ${sentenceList(uses)}` : ""
  }. Don't ask more than one question.`;
}
