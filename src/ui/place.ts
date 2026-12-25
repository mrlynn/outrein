import { modelName, type ModelEntry } from "../api";

/** Where a server's models run, as place.rs has it. */
export type Place = NonNullable<ModelEntry["place"]>;

type Known = Record<string, { name: string; place: Place }>;

const KEY = "outrein.places";

function known(): Known {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Known;
  } catch {
    return {};
  }
}

/**
 * Keeps where each server is, so a reply or a run can say where it came from
 * after the server is gone or switched off.
 */
export function rememberPlaces(models: ModelEntry[]) {
  const all = known();
  for (const m of models) {
    // Ollama's cloud models say so in their name. The server itself is where it is.
    if (!m.place || ollamaCloud(m.key)) continue;
    all[m.backendId] = { name: m.backendName, place: m.place };
  }
  localStorage.setItem(KEY, JSON.stringify(all));
}

/** As `named_as_cloud` in ollama.rs has it. */
function ollamaCloud(key: string): boolean {
  const [server, name] = key.includes("::") ? key.split("::", 2) : ["ollama", key];
  return server === "ollama" && /:(.*-)?cloud$/.test(name);
}

/** "This Mac", "Studio" or "OpenRouter, in the cloud". Null when nobody knows any more. */
export function whereItRan(key: string): string | null {
  if (ollamaCloud(key)) return "Ollama, in the cloud";
  const id = key.includes("::") ? key.slice(0, key.indexOf("::")) : "ollama";
  const server = known()[id];
  if (!server) return null;
  return server.place === "thisMac" ? "This Mac" : server.place === "network" ? server.name : `${server.name}, in the cloud`;
}

/** A model's name, and where it ran unless that was this Mac. */
export function nameAndPlace(key: string): string {
  const where = whereItRan(key);
  return where && where !== "This Mac" ? `${modelName(key)} · ${where}` : modelName(key);
}

/** What to call a model's place beside its name. Nothing for this Mac, which is the usual one. */
export function placeLabel(m: Pick<ModelEntry, "place">): string | null {
  return m.place === "cloud" ? "Cloud" : m.place === "network" ? "On your network" : null;
}

export const PLACE_SAYS: Record<Place, string> = {
  thisMac: "Runs on this Mac.",
  network: "Runs on another computer on your network. What you send goes there.",
  cloud: "Runs in the cloud. What you send, and any files it opens, leaves your computers.",
};

/** Models that can hold a conversation. Ones that turn text into numbers or speech are left out. */
export function chatModels(models: ModelEntry[]): ModelEntry[] {
  return models.filter((m) => m.capabilities?.chat !== false);
}

/** Models that work without the person may use. It refuses the others, so they aren't on offer for it. */
export function worksAlone(models: ModelEntry[]): ModelEntry[] {
  return models.filter((m) => m.unattended !== false);
}

/** The model to fall back on when nobody chose one. Never one in the cloud: that has to be picked. */
export function firstAtHome(models: ModelEntry[]): string {
  return models.find((m) => m.place !== "cloud")?.key ?? "";
}
