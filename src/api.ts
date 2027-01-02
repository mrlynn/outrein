import type { UsageSharingView } from "./usage/types";
import type { SynthesisIdea } from "./sleep/synthesis";
import type { NewsSettings, NewsFeed } from "./morning/news";
import type { KnowledgeData, KnowledgeConnection, KnowledgeContextLayer } from "./sleep/knowledge";
import { Channel, invoke } from "@tauri-apps/api/core";
import type { ImportOptions, ImportPreview, ImportProgress, ImportSummary } from "./import/types";
import type { BackupProgress, BackupSummary, DataReport, DataState } from "./backup/types";
import type { TokenLens } from "./tokens/lens";
import type { CliStatus } from "./cli/status";
import type { MeterReport, RecipeInfo, RecipeRun, RecipeRunView } from "./recipes/types";
import type { CollisionChoice, RecipeSharePreview } from "./recipes/share";
import type { GalleryFetch } from "./recipes/gallery";
import type { RecipeDocument } from "./recipes/document";
import type { TalkTiming } from "./ui/talkTiming";

/** How an Ollama model's size compares with the configured VRAM budget. */
export type VramFit = "fits" | "tight" | "spill";

export interface ModelCapabilities {
  /** null means unreported, not unsupported. */
  chat: boolean | null;
  vision: boolean | null;
  tools: boolean | null;
  embeddings: boolean | null;
  modelType: string | null;
  contextLength: number | null;
}

export interface ModelEntry {
  /** `backend::model`: what conversations store and the backend resolves. */
  key: string;
  name: string;
  backendId: string;
  backendName: string;
  size: number;
  parameterSize: string | null;
  quantization: string | null;
  /** True when the server reports this model loaded in memory. */
  loaded: boolean;
  sizeVram: number | null;
  expiresAt: string | null;
  /** Null for non-Ollama models and when no VRAM budget is known. */
  fit: VramFit | null;
  /** Family from the model server, when it sent one. */
  family: string | null;
  capabilities?: ModelCapabilities;
  /** Where it runs: here, on another computer the person owns, or in the cloud. */
  place?: "thisMac" | "network" | "cloud";
  /** Why Auto leaves it alone: it runs on another computer, or in Ollama's cloud. */
  away?: "server" | "cloud" | null;
  /** False when work that goes on without the person refuses it. */
  unattended?: boolean;
  /** Dollars for a million tokens, read and written, from a provider that charges. */
  price?: { prompt: number; completion: number } | null;
}

export interface RuntimeSettings {
  /** `"auto"` or a number of gigabytes. */
  vramBudget: string;
  /** A duration such as `15m`, or `-1` to keep the model loaded. */
  keepAlive: string;
  detectedVramGb: number | null;
  /** Ollama embedding model for `search_code`. Empty until one is chosen. */
  embeddingModel: string;
  /** Seatbelt toggle. On by default on macOS. */
  shellSandbox: boolean;
  /** True when `sandbox-exec` will wrap shell commands. */
  shellSandboxActive: boolean;
  shellSandboxNote: string;
  /** When on, chat requests ask the model server for token log probabilities. */
  tokenLens: boolean;
  /** Watts typed in Settings. Empty means the automatic choice. */
  powerWatts: string;
  powerWattsEffective: number;
  /** `measured` or `estimated`. */
  powerSource: string;
  powerDetail: string;
  powerChip: string;
  usdPerKwh: number;
  prices: PriceTable;
  pricesCustom: boolean;
}

export interface PriceEntry {
  id: string;
  name: string;
  provider: string;
  inputPerMillionUsd: number;
  outputPerMillionUsd: number;
  sourceUrl: string;
  asOf: string;
}

export interface PriceTable {
  asOf: string;
  note: string;
  models: PriceEntry[];
}

export interface CloudQuote {
  id: string;
  name: string;
  provider: string;
  usd: number;
  sourceUrl: string;
  asOf: string;
}

/** A local energy and hosted-price estimate. The numbers are estimates. */
export interface CostEstimate {
  summary: string;
  energyWh: number | null;
  electricityUsd: number | null;
  cloud: CloudQuote[];
  whPerPassed: number | null;
  watts: number;
  powerSource: string;
  durationBasis: string;
  durationNs: number | null;
  promptTokens: number | null;
  completionTokens: number | null;
  passed: number;
  complete: boolean;
  usdPerKwh: number;
  priceAsOf: string;
  assumptions: string[];
}

export interface IndexStatus {
  workspace: string;
  configuredModel: string;
  indexedModel: string | null;
  fileCount: number;
  chunkCount: number;
  updatedAt: string | null;
  truncated: boolean;
}

export function modelFitLabel(fit: VramFit | null | undefined): string | null {
  switch (fit) {
    case "fits":
      return "Fits";
    case "tight":
      return "Tight";
    case "spill":
      return "May spill";
    case null:
    case undefined:
      return null;
    default: {
      const unexpected: never = fit;
      return unexpected;
    }
  }
}

export function modelFitTitle(fit: VramFit | null | undefined): string | null {
  switch (fit) {
    case "fits":
      return "Fits in the configured VRAM budget";
    case "tight":
      return "Close to the VRAM budget";
    case "spill":
      return "Larger than the VRAM budget; layers may spill to CPU";
    case null:
    case undefined:
      return null;
    default: {
      const unexpected: never = fit;
      return unexpected;
    }
  }
}

/** Short status for pickers: loaded, and whether the model fits in VRAM. */
export function modelStatus(model: Pick<ModelEntry, "loaded" | "fit">): string | null {
  const parts = [model.loaded ? "Loaded" : null, modelFitLabel(model.fit)].filter(
    (part): part is string => part !== null,
  );
  return parts.length ? parts.join(" · ") : null;
}

export function modelOptionLabel(model: ModelEntry): string {
  const status = modelStatus(model);
  return status ? `${model.name} · ${model.backendName} · ${status}` : `${model.name} · ${model.backendName}`;
}

export interface ModelList {
  models: ModelEntry[];
  unreachable: { backendId: string; backendName: string; error: string }[];
  warnings?: string[];
}

export interface BackendConfig {
  id: string;
  name: string;
  kind: "ollama" | "openai" | "omlx" | "engine";
  baseUrl: string;
  /** A key just typed, on its way to the Keychain. An empty one removes the saved key. */
  apiKey: string | null;
  /** Set when a key is saved in the Keychain. The key itself never comes back here. */
  keyRef?: string | null;
  enabled: boolean;
  builtin: boolean;
  /** Outrein may use this server by itself although it isn't on this Mac. */
  auto?: boolean;
  /** Set for a connected cloud provider. It has its own section in Settings. */
  hosted?: CloudSettings;
}

/** A cloud model on offer, as its provider describes it (hosted.rs). */
export interface CloudModel {
  id: string;
  name: string;
  context: number | null;
  vision: boolean;
  /** Dollars for a million tokens, read and written. */
  prompt: number;
  completion: number;
}

/** What the person decided about a connected cloud provider. */
export interface CloudSettings {
  provider: string;
  /** Dollars a month. */
  limit: number;
  /** In the picker. Pip offers the first. */
  models: CloudModel[];
  memories: boolean;
  /** Whether Pip may look back at other chats for it. */
  pastChats: boolean;
  offer: boolean;
}

export interface CloudStatus {
  provider: string;
  name: string;
  /** Null until it is connected. */
  settings: CloudSettings | null;
  /** Dollars used this month, when known. */
  spent: number | null;
  /** The limit the provider keeps for this key, and what is left of it. */
  keyLimit: number | null;
  keyLeft: number | null;
  /** Where that limit is set and the key deleted. */
  keyPage: string | null;
  problem: string | null;
}

/** What a yes to one job in the cloud means. */
export interface CloudOffer {
  to: string;
  toName: string;
  provider: string;
  /** Dollars, guessed from the turn just now. */
  estimate: number | null;
  messages: number;
  memories: boolean;
  pastChats: boolean;
}

/** A GGUF model in the built-in engine's folder. */
export interface LlamaModel {
  name: string;
  size: number;
  path: string;
  /** Set when it was published without a lookup table it needs, so it can't load yet. */
  missingTable?: { /** The download that completes it; null when Outrein knows of none. */ request: GgufRequest | null; sizeBytes: number | null } | null;
}

/** The built-in llama.cpp engine. */
/** Where Outrein keeps the models it stores itself. */
export interface ModelsLocationStatus {
  path: string;
  defaultPath: string;
  custom: boolean;
  available: boolean;
  message: string | null;
  bytes: number;
  pendingRemove: string | null;
  moving: boolean;
}

export interface ModelsMovePreview {
  from: string;
  to: string;
  bytes: number;
  freeBytes: number | null;
  enoughSpace: boolean;
  needsMove: boolean;
  destAvailable: boolean;
  message: string | null;
}

export type ModelsMoveEvent =
  | { event: "progress"; data: { label: string; done: number; total: number } }
  | { event: "waiting"; data: { message: string } }
  | { event: "finished"; data: { pendingRemove: string | null } };

export interface LlamaStatus {
  available: boolean;
  problem: string | null;
  running: boolean;
  port: number | null;
  version: string | null;
  modelsDir: string;
  models: LlamaModel[];
  context: number;
  lastError: string | null;
  logPath: string;
}

/** Where a model on this Mac was found. New places can be added, so treat unknown ones as "folder". */
export type LocalSource = "engine" | "ollama" | "lmstudio" | "omlx" | "huggingface" | "llamacpp" | "jan" | "gpt4all" | "folder";

/** A model already on this Mac (see src-tauri/src/localmodels.rs). */
export interface LocalModel {
  /** Stable between scans, and unique within one. */
  id: string;
  name: string;
  source: LocalSource;
  format: "gguf" | "mlx" | "safetensors";
  kind: "chat" | "embedding" | "other";
  /** The main file, or the folder of a model stored as safetensors. */
  path: string;
  files: string[];
  sizeBytes: number;
  quant: string | null;
  arch: string | null;
  /** owner/name on Hugging Face, when the folder says so. */
  repo: string | null;
  inEngine: boolean;
  /** What the built-in engine calls it, when it has it. */
  engineName: string | null;
  /** Why the built-in engine can't run it; null means adoptLocalModel will work. */
  problem: string | null;
}

export interface LocalScan {
  models: LocalModel[];
  /** Everywhere the scan looked, whether or not the folder exists. */
  folders: { path: string; source: LocalSource; found: boolean; count: number }[];
}

/** What deleting a model would do (see src-tauri/src/modelstore.rs). */
export interface ModelRemoval {
  /** Space that comes free; null when its files can't be seen from here. */
  freedBytes: number | null;
  /** Part of that: a lookup table no other model needs. */
  tableBytes: number;
  /** Files stay on the disk because something else holds them too. */
  shared: boolean;
  /** Who that is, as far as a scan can tell. */
  keepers: { source: LocalSource; name: string }[];
  /** Assistants and projects set to use it. */
  usedBy: string[];
  /** Why it can't be deleted now. */
  busy: string | null;
}

/** Something Outrein downloaded beside the chat models. */
export interface DownloadedExtra {
  id: string;
  kind: "unfinished" | "table" | "image" | "listening" | "voice";
  name: string;
  sizeBytes: number;
  /** For a lookup table: the models that need it. It goes with the last one. */
  neededBy: string[];
  busy: boolean;
}

export interface MachineFacts {
  chip: string;
  memoryBytes: number | null;
  osVersion: string;
  /** Free space where models are kept. */
  freeBytes: number | null;
}

/** One model the first run can offer, from `first_run_plan`. */
export interface FirstRunPick {
  name: string;
  label: string;
  sizeBytes: number;
  why: string;
  gguf: GgufRequest & { sizeBytes: number };
  noRoom: boolean;
}

export interface FirstRunPlan {
  chip: string;
  memoryBytes: number | null;
  freeBytes: number | null;
  unifiedMemory: boolean;
  pick: FirstRunPick | null;
  others: FirstRunPick[];
  reason: string;
}

export interface FoundServer {
  id: string;
  name: string;
  url: string;
  models: string[];
}

export interface FirstRunFailure {
  kind: "network" | "disk" | "interrupted" | "engine" | "other" | string;
  title: string;
  body: string;
  fix: string;
}

/** A Hugging Face download for the built-in engine (see ui/recommend.ts). */
export interface GgufRequest {
  name: string;
  repo: string;
  files: string[];
  /** Set when this is a lookup table for a model the engine has, by the engine's name. */
  forModel?: string;
}

export type EngineDownloadEvent =
  | { event: "progress"; data: { file: string; done: number; total: number; bytesPerSec: number } }
  | { event: "finished"; data: { name: string } };

export type ToolMode = "auto" | "native" | "prompt";

export type TuningDialId = "toolMode" | "promptStyle" | "context" | "toolSet" | "temperature" | "selfCheck" | "handoff";

/** One setting in the "Tuned for this model" list. */
export interface TuningDial {
  id: TuningDialId;
  title: string;
  value: string;
  label: string;
  reason: string;
  /** How much this rests on, such as "Measured twice". Empty when the person chose it. */
  evidence: string;
  confidence: "none" | "low" | "solid";
  samples: number;
  custom: boolean;
  /** What Reset goes back to. */
  autoLabel: string;
  choices: { value: string; label: string }[];
}

export interface ModelTuning {
  model: string;
  measured: boolean;
  enabled: boolean;
  /** Measurements moved at least one setting that is in use. */
  tuned: boolean;
  computedAt: string;
  dials: TuningDial[];
}

/** The setting a suggestion changes when it is accepted. */
export interface SuggestedChange {
  dial: TuningDialId;
  value: string;
  /** The setting's name and the new value, as the tuning list words them. */
  title: string;
  label: string;
  /** Failure kinds this answers. */
  kinds: string[];
}

export interface ModelPrefs {
  /** The window in use: the chosen one, or the automatic one when numCtxAuto. */
  numCtx: number;
  /** No window chosen: Outrein sizes it from the model's limit and the Mac's memory. */
  numCtxAuto?: boolean;
  /** Effective server context limit, when advertised. */
  maxCtx?: number | null;
  temperature: number | null;
  /** null leaves thinking up to the model. */
  think: boolean | null;
  /** null omits the option and leaves the model server's default. */
  topP: number | null;
  topK: number | null;
  seed: number | null;
  numPredict: number | null;
}

export interface ContextUsage {
  used: number;
  window: number;
  /** Tokens the server counted in the prompt, once the reply has started. */
  promptEvalCount?: number | null;
  /** True when the server filled `num_ctx` and dropped the front of the prompt. */
  truncated?: boolean;
}

export interface Profile {
  id: string;
  name: string;
  systemPrompt: string;
  model: string | null;
  /** Planning and read-only exploration. Null keeps the chat model. */
  fastModel: string | null;
  /** Edits, the step after exploration, and retries. Null keeps the chat model. */
  heavyModel: string | null;
  /** Shell command run after a turn changes files, for example `npm test`. */
  verifyCommand: string | null;
  /** Extra attempts after a failed verify. Null uses the default of 2. */
  verifyMaxRetries: number | null;
  /** Stage file edits for review instead of writing them immediately. */
  reviewEdits: boolean;
  /** Start each turn in plan mode: read-only tools, then a plan to approve. */
  planFirst: boolean;
  useTools: boolean;
  /** null allows every tool; `server__*` allows all of an MCP server's tools. */
  allowedTools: string[] | null;
  /** An emoji shown beside the assistant's name. */
  icon?: string | null;
  /** What it's for, in a few words. */
  tagline?: string | null;
  /** The bird it is drawn as (`LOOKS`). Without one, the emoji is shown. */
  look?: string | null;
  /** Shown on Home when it is picked. */
  greeting?: string | null;
  /** How it sounds, in a word each. */
  tone?: string[];
  /** Something it would really say. */
  sample?: string | null;
  /** The job kit its models are tested on. Without one, `kitFor` suggests it. */
  kit?: string | null;
}

/** A test of one model on one job kit, while it goes. */
export interface ModelTestRunning {
  model: string;
  kit: string;
  kitTitle: string;
  /** The job it is on, by title. */
  job: string | null;
  done: number;
  total: number;
  passed: number;
  secondsLeft: number | null;
  stopping: boolean;
}

export interface ModelTestEnded {
  model: string;
  kit: string;
  kitTitle: string;
  done: number;
  total: number;
  passed: number;
  stopped: boolean;
  error: string | null;
}

export interface ModelTestState {
  running: ModelTestRunning | null;
  ended: ModelTestEnded | null;
}

/** How one model did on one kit on this Mac. */
export interface TestedModel {
  model: string;
  kit: string;
  /** Jobs passed on every try, on some, and tried. */
  always: number;
  sometimes: number;
  jobs: number;
  /** Times it went through the jobs. */
  rounds: number;
  /** So few passed the first time round that it isn't worth going on. */
  stoppedEarly: boolean;
  medianSeconds: number;
  tokensPerSecond: number | null;
  testedAt: string;
  finished: boolean;
  /** The jobs or Outrein have changed since. */
  outdated: boolean;
  /** Jobs it didn't always pass, by title. */
  missed: string[];
  /** Nothing tested here is clearly better. */
  level: boolean;
}

export interface ModelTests {
  kits: { id: string; title: string; summary: string; jobs: number }[];
  /** Best first within a kit. */
  tested: TestedModel[];
}

/** Keys saved before multiple backends existed are plain Ollama model names. */
export function normalizeModelKey(key: string): string {
  return key.includes("::") ? key : `ollama::${key}`;
}

export function modelName(key: string): string {
  const i = key.indexOf("::");
  return i >= 0 ? key.slice(i + 2) : key;
}

/** A chat's scratch folder: where tools work when no workspace folder is chosen. */
export interface ScratchInfo {
  path: string;
  exists: boolean;
  /** Newest first, at most 50. Paths are relative to the scratch folder. */
  files: { path: string; bytes: number }[];
  fileCount: number;
  bytes: number;
}

export interface ScratchPromoted {
  workspace: string;
  moved: number;
  /** Names already taken in the folder, as "old → new". */
  renamed: string[];
}

export interface StepLimitSettings {
  /** Tool steps one turn may take before it stops without a final answer (5 to 500), or 0 for no limit. */
  maxSteps: number;
}

export interface ScratchSettings {
  /** Remove scratch folders untouched for this many days. 0 keeps them. */
  retentionDays: number;
}

export type Speaker = "you" | "them";

/** One thing somebody said on a call. Times are seconds from the start. */
export interface MeetingLine {
  who: Speaker;
  /** Which of the voices on the other side, from 1, when it is known. */
  speaker: number | null;
  start: number;
  end: number;
  text: string;
}

/** A call Pip wrote down, kept beside its chat. */
export interface Meeting {
  conversationId: string;
  app: string;
  /** Pip is still listening. */
  live: boolean;
  startedAt: string;
  seconds: number;
  lines: MeetingLine[];
  /** Who the numbered speakers are, as far as the person has said. */
  names: Record<number, string>;
}

/** A call as the Meetings page lists it. */
export interface MeetingRow {
  conversationId: string;
  title: string;
  app: string;
  live: boolean;
  startedAt: string;
  seconds: number;
  projectId: string | null;
  /** Everyone the person has named. */
  people: string[];
  /** Voices nobody has named yet. */
  unnamed: number;
  /** How far the notes are; null when nobody asked for any. */
  notes: NotesState | null;
  problem: string | null;
  partsDone: number;
  partsTotal: number;
  summary: string | null;
  /** Follow-ups that aren't ticked off, whoever they are for. */
  followUps: number;
}

/** "held" waits for a yes, because the model isn't on this Mac (listen/notes.rs). */
export type NotesState = "waiting" | "writing" | "done" | "failed" | "stopped" | "held";
export type MeetingItemKind = "summary" | "decided" | "todo" | "open";

/** One line of a call's notes. */
export interface MeetingItem {
  id: number;
  kind: MeetingItemKind;
  text: string;
  /** Who does it: "You", a name, or null when nobody was named. */
  owner: string | null;
  /** By when, in the words that were used. */
  due: string | null;
  /** The start of the line it comes from; null when that couldn't be found. */
  at: number | null;
  done: boolean;
}

export interface MeetingNotes {
  state: NotesState;
  /** What went wrong, or where the model runs when it is "held". */
  problem: string | null;
  model: string | null;
  partsDone: number;
  partsTotal: number;
  edited: boolean;
  writtenAt: string | null;
  items: MeetingItem[];
}

/** Something the person said they would do, and the call it was in. */
export interface FollowUp extends MeetingItem {
  conversationId: string;
  title: string;
  startedAt: string;
}

/** Where words were said in one call. */
export interface MeetingFound {
  conversationId: string;
  /** The best few lines, in the order they were said. Matches in a snippet sit between U+0002 and U+0003. */
  lines: { start: number; who: string; snippet: string }[];
  /** How many more lines match. */
  more: number;
  /** What the notes say about it. */
  notes: { kind: MeetingItemKind; snippet: string; at: number | null }[];
}

/** The call Pip is listening to now. */
/** One thing Outrein is doing (activity.rs). */
export interface Job {
  id: string;
  kind:
    | "chat" | "recipe" | "goal" | "ratchet" | "sleep" | "call"
    | "download" | "imageDownload" | "listenDownload"
    | "kits" | "probes" | "lab" | "bakeoff" | "recall" | "prove" | "fitness"
    | "index" | "measure" | "project" | "quickAsk" | "replay" | "backup" | "import" | "assistant" | "notes";
  title: string;
  /** What it is on at the moment. */
  detail: string;
  model: string | null;
  projectId: string | null;
  chatId: string | null;
  /** Unix milliseconds. */
  startedAt: number | null;
  done: number | null;
  total: number | null;
  unit: "steps" | "bytes";
  state: "running" | "waiting" | "stopping";
  /** Started by a command in a terminal. */
  terminal: boolean;
  canStop: boolean;
  /** The waiting ask, when Allow and Deny can be answered here. */
  askId?: string | null;
}

export interface ActivityRecord {
  id: string;
  kind: string;
  title: string;
  detail: string;
  model: string | null;
  projectId: string | null;
  chatId: string | null;
  startedAt: number;
  endedAt: number | null;
  outcome: "done" | "failed" | "stopped" | "interrupted" | string;
  summary: string;
  reason: string;
  canRetry: boolean;
  seen: boolean;
  terminal: boolean;
}

export interface ActivityNeed {
  id: string;
  kind: string;
  title: string;
  detail: string;
  chatId: string | null;
  projectId: string | null;
  recipeRunId: string | null;
  action: "allow" | "approve" | "resume" | "open" | string;
  askId: string | null;
}

export interface ActivityFeed {
  running: Job[];
  needs: ActivityNeed[];
  done: ActivityRecord[];
  /** How many things wait in other tools, which only Roost shows. */
  elsewhere?: number;
  badge: number;
}

/** A command that Claude Code asks about and that can be allowed or denied in Roost (roost/answer.rs). */
export interface RoostAsk {
  id: string;
  /** All of it, as it would run. */
  command: string;
  folder: string;
  /** What the assistant says it is for. */
  reason: string;
  /** It would run outside the copy that its assistant is locked in. */
  outside: boolean;
  /** Whether "Always allow" can be offered for it. Always false for Codex. */
  remember: boolean;
}

/** Where a remembered "Always allow" rule holds (roost/answer.rs). */

/** A rule Roost added to Claude Code's own settings, shown under Connections. */
export interface RoostRemembered {
  id: string;
  command: string;
  /** "everywhere" isn't offered any more, but one made earlier still holds. */
  scope: "project" | "everywhere";
  /** The project's folder; empty for "everywhere". */
  project: string;
  at: number;
}

/** One piece of work on Roost, from any source (roost.rs). */
export interface RoostWork {
  id: string;
  /** `outrein`, or another tool on this Mac, such as `claude-code`. */
  source: string;
  /** That tool's name. Null for Outrein's own work. */
  app: string | null;
  /** The assistant that did it; null is Pip. */
  who: Pick<Profile, "id" | "name" | "icon" | "look"> | null;
  kind: string;
  title: string;
  detail: string;
  /** What another tool does right now: the kind of step and its file, and when it began. */
  /** `free`: Claude Code runs commands without asking, which the person chose there. */
  step: { text: string; at: number; free?: boolean } | null;
  projectId: string | null;
  projectName: string | null;
  chatId: string | null;
  stage: "working" | "waiting" | "finished" | "stopped" | "failed" | "unheard";
  startedAt: number | null;
  /** When it began to wait. */
  since: number | null;
  endedAt: number | null;
  action: "allow" | "approve" | "resume" | "open" | "goTo" | "link" | string | null;
  askId: string | null;
  ask: RoostAsk | null;
  recipeRunId: string | null;
  terminal: boolean;
  /** Another tool's id for it. */
  session: string | null;
  /** Where it is on the web. */
  link: string | null;
  /** The branch it is on. Only on the board. */
  branch?: string | null;
}

/** A piece of work on Roost's board (roost/board.rs). */
export interface RoostCard {
  /** `owner/name#12`, `roost-7`, or the id of the session. */
  id: string;
  column: "ideas" | "ready" | "working" | "checking" | "done";
  /** `own` is one the person wrote in Roost. */
  kind: "issue" | "own" | "pullRequest" | "session";
  title: string;
  /** What the person wrote on a card of their own. */
  note: string;
  /** The person wrote it: a card of their own, or an issue. */
  mine: boolean;
  number: number | null;
  link: string | null;
  projectId: string | null;
  projectName: string | null;
  pulls: RoostPull[];
  /** Its branches on GitHub, while there is no pull request. The newest comes first. */
  branches: RoostBranch[];
  /** The sessions at work on it now. */
  work: RoostWork[];
  /** Assistants that its newest commit names as an author. */
  by: { source: string; app: string }[];
  /** The session that Roost started and that is at work on it, or else the newest. */
  started: { tool: RoostStarter; job: RoostStartJob; session: string; folder: string; branch: string; running: boolean } | null;
  /** `owner/name` on GitHub, where its work would go. */
  repo: string | null;
  /** The assistant in the cloud that got it, while nothing was heard. */
  handed: { to: RoostCloud; at: number } | null;
  /** When it was finished. */
  ended?: number | null;
}

export interface RoostBranch {
  /** `owner/name`. */
  repo: string;
  /** The branch that pull requests go to. */
  base: string;
  name: string;
  /** When its newest commit was made. */
  at: number;
}

/** A branch on GitHub that belongs to no card. */
export interface RoostLoose extends RoostBranch {
  by: { source: string; app: string }[];
  projectName: string | null;
}

export interface RoostPull {
  number: number;
  /** The person opened it. */
  mine: boolean;
  link: string;
  detail: string;
  waiting: boolean;
  since: number | null;
  /** Its newest commit. Empty when only the issue names it. */
  commit: string;
  branch: string;
  /** When that commit was made. */
  pushed: number | null;
  proofs: RoostProof[];
  /** How many commits failed testing or a review. */
  rounds: number;
  /** What deserves a look before it is merged. */
  look: string[];
  /** The question an assistant waits with (roost/status.rs). Only for the person to read. */
  asks: { text: string; link: string } | null;
}

/** A result of testing or reviewing that somebody left on a pull request (roost/proof.rs). The newest comes last. */
export interface RoostProof {
  job: "test" | "review";
  pass: boolean;
  /** It is about the newest commit. */
  current: boolean;
  /** The key of an assistant, as the comment says. */
  by: string | null;
  at: number | null;
  link: string;
  lines: string[];
}

/** An assistant on a card, or one that can be chosen for work. */
export interface RoostHand {
  /** Its source, and for an assistant of Outrein's its id: `outrein:w`. */
  key: string;
  name: string;
  who: RoostWork["who"];
  app: string | null;
}

export type RoostJob = "build" | "test" | "review";
/** An assistant that Roost can start. */
export type RoostStarter = "claude-code" | "codex";
/** An assistant that works in the cloud, and that a card can be handed to (roost/hand.rs). */
export type RoostCloud = "claude" | "chatgpt" | "grok-bot";
/** What an assistant can be started for. Nobody is chosen for a fix. */
export type RoostStartJob = RoostJob | "fix";

export interface RoostBoard {
  /** `silent` when GitHub didn't answer. */
  github: "off" | "asking" | "silent" | "on";
  cards: RoostCard[];
  /** Everyone who can be chosen. */
  crew: RoostHand[];
  /** Who the person wants for a job. An empty `card` stands for all cards without a choice of their own. */
  choices: { card: string; job: RoostJob; who: string[] }[];
  /** The projects a card can be for. */
  projects: { id: string; name: string; hidden: boolean }[];
  /** The assistants that can be started from a card. */
  canStart: RoostStarter[];
  /** The assistants in the cloud that can get a card. */
  canHand: RoostCloud[];
  /** The newest comes first. */
  branches: RoostLoose[];
}

/** A copy of a project that a start made, and that is still there. */
export interface RoostCopy {
  job: RoostStartJob;
  folder: string;
  branch: string;
  /** What would be lost, so that it can't be removed now. */
  unsaved: string | null;
}

/** What starting an assistant on a card would do (roost/start.rs). */
export interface RoostPlan {
  card: string;
  tool: RoostStarter;
  job: RoostStartJob;
  /** The commit to look at or to fix. Empty for building. */
  commit: string;
  name: string;
  text: string;
  folder: string;
  branch: string;
  base: string;
  /** The copy from an earlier start, where it goes on. */
  copy: string | null;
}

/** Another assistant or service that Roost knows by name (roost/tools.rs). */
export interface RoostTool {
  id: "claude-code" | "codex" | "github" | string;
  name: string;
  /** Its command is on this Mac. */
  found: boolean;
  /** Empty until the person has chosen. */
  choice: "on" | "off" | "";
  plugin: boolean;
  /** The plugin has said something since it was added. */
  heard: boolean;
  /** When it last said anything, in Unix milliseconds. */
  last: number | null;
  /** It joined by leaving notes, without code of Outrein's own for it. */
  reports: boolean;
  /** The person is told when its work begins to wait. */
  alerts: boolean;
  /** Its commands can be allowed or denied in Roost. Null when Outrein can't do that for it. */
  answers: boolean | null;
}

/** Something that began to wait for the person (roost/alerts.rs). It never says what is asked. */
export interface RoostAlert {
  id: string;
  /** Who asks. */
  from: string;
  title: string;
  project: string | null;
  chatId: string | null;
}

export interface ActivityNow {
  jobs: Job[];
  /** Models Ollama holds in memory. */
  loaded: { name: string; bytes: number }[];
}

export interface Listening {
  conversationId: string;
  app: string;
  phase: "preparing" | "listening" | "finishing";
  /** When listening began, in Unix milliseconds. */
  since: number | null;
  note: string | null;
  /** Sides that give only silence, probably for want of permission. */
  silent: Speaker[];
  /** Why nobody is told apart on this call, when that failed. */
  mixedUp: string | null;
  /** Pip has a seat of its own on the call, under this name. */
  seat: string | null;
}

/** A voice on this Mac: one macOS has, or the natural one Outrein downloads. */
export interface Voice {
  id: string;
  name: string;
  /** Such as "en-US". */
  language: string;
  quality: "standard" | "enhanced" | "premium" | "natural";
}

/** The small model that answers Talk with Pip. */
export interface TalkVoiceStatus {
  ready: boolean;
  running: boolean;
  warm: boolean;
  done: number;
  total: number;
  bytesPerSec: number;
  error: string | null;
  together: boolean;
  degrade: boolean;
  model: string;
  label: string;
  bytes: number;
  memory: number;
  ram: number | null;
}

/** The natural voice: here, on its way or missing. */
export interface NaturalVoice {
  ready: boolean;
  /** It is downloading now, or being loaded for the first time. */
  running: boolean;
  done: number;
  total: number;
  bytesPerSec: number;
  error: string | null;
  /** Why this build or computer can't use it. */
  unavailable: string | null;
  /** Why the Mac's own voice spoke instead, the last time it did. */
  trouble: string | null;
}

/** Words on their way from the microphone to the message box. */
export interface Dictation {
  id: number;
  phase: "permission" | "preparing" | "recording" | "finishing";
  /** When the microphone opened, in Unix milliseconds. */
  since: number | null;
  /** It ends by itself after this long. */
  limitSeconds: number;
}

export type DictationEnd = { id: number } & (
  | { how: "text"; text: string; note: string | null }
  /** Hands free only: no words came. `waited` when nobody spoke for a while. */
  | { how: "nothing"; waited: boolean }
  | { how: "cancelled" }
  | { how: "denied" }
  | { how: "failed"; why: string }
);

export interface ListenSources {
  /** Why this computer can't listen. */
  problem: string | null;
  apps: { key: string; name: string; calling: boolean }[];
  microphones: { name: string; usual: boolean }[];
  models: ListenModels;
}

/** A model Pip needs to listen: one for the words, one to tell voices apart. */
export interface ListenModel {
  kind: "words" | "voices";
  name: string;
  done: number;
  total: number;
  ready: boolean;
}

export interface ListenModels {
  models: ListenModel[];
  /** They are downloading now. */
  running: boolean;
  bytesPerSec: number;
  /** Why the last try stopped, when it wasn't on purpose. */
  error: string | null;
  /** False in a build from source without the program that tells voices apart. */
  tellsApart: boolean;
}

export interface ListenStart {
  /** A call app's key, "everything", or null for whichever app starts a call. */
  target: string | null;
  /** A microphone's name, "off", or null for the one the Mac uses. */
  mic: string | null;
  /** A link to a call. Pip takes its own seat there, whatever the target and mic. */
  link: string | null;
  project: string | null;
  model: string | null;
}

export interface Conversation {
  id: string;
  title: string;
  model: string | null;
  workspace: string | null;
  profileId: string | null;
  compareGroup: string | null;
  /** Pip picks the model for each message. `model` is then the last one picked. */
  autoModel?: boolean;
  /** Null inherits the profile. True or false overrides it for this chat. */
  reviewEdits: boolean | null;
  /** Null inherits the profile's plan mode. True or false overrides it for this chat. */
  planFirst: boolean | null;
  /** The project the chat belongs to. */
  projectId?: string | null;
  /** `chatgpt` or `claude` when the chat came from an export. */
  importSource?: string | null;
  /** A call was written down in this chat, so it is listed under Meetings. */
  meeting?: boolean;
  /** When the chat was pinned to the top of the sidebar, or null. */
  pinnedAt?: string | null;
  /** When the chat was archived out of the sidebar, or null. */
  archivedAt?: string | null;
  createdAt: string;
  updatedAt: string;
}

/** The best match for a search in one chat. */
export interface SearchHit {
  conversationId: string;
  messageId: string;
  role: string;
  /** Words around the match. Matches sit between U+0002 and U+0003. */
  snippet: string;
}

export interface ToolCall {
  id: string;
  name: string;
  arguments: Record<string, unknown>;
  /** Unified diff for write_file and search_replace. */
  diff?: string | null;
  /** Extra context, such as whether a shell command is sandboxed. */
  note?: string | null;
}

export type Permission = "allow" | "ask" | "deny";

export type AssistantJobKind = "task" | "inbox";

/** Work an assistant does by itself (jobs.rs). */
export interface AssistantJob {
  id: string;
  profileId: string;
  kind: AssistantJobKind;
  /** What to do, or for the inbox, what counts as clutter. */
  task: string;
  /** Sunday is 0. */
  days: number[];
  /** "07:00", as many as wanted. */
  times: string[];
  model: string | null;
  on: boolean;
}

export interface AssistantRun {
  id: string;
  jobId: string;
  profileId: string;
  /** The assistant's name. */
  name: string;
  kind: AssistantJobKind;
  startedAt: string;
  endedAt: string | null;
  /** Paused means Gmail has to be signed in to first. */
  state: "running" | "done" | "stopped" | "failed" | "paused";
  summary: string;
  chatId: string | null;
  /** Looked and moved nothing. */
  trial: boolean;
  looked: number;
  mail: { threadId: string; sender: string; subject: string; why: string; state: "cleared" | "would" | "back" }[];
}

export interface AssistantPlan {
  jobs: AssistantJob[];
  runs: AssistantRun[];
  gmail: "off" | "signedOut" | "ready" | "down";
}

export interface ToolSetting {
  name: string;
  description: string;
  risk: string;
  /** "Built-in" or the MCP server's name. */
  source: string;
  permission: Permission;
}

export type McpStatus =
  | { state: "stopped" }
  | { state: "starting" }
  | { state: "running"; serverName: string | null; protocolVersion: string; toolCount: number }
  | { state: "failed"; error: string };

export interface McpServer {
  id: string;
  name: string;
  command: string;
  args: string[];
  env: Record<string, string>;
  enabled: boolean;
  url?: string | null;
  headers?: Record<string, string>;
  hasAuthToken?: boolean;
  /** Recent stderr lines from a stdio server. */
  stderr?: string[];
  status: McpStatus;
}

/**
 * `approve` allows once. `alwaysAllow` sets the tool to Allow. For a folder
 * ask, `allowFolder` keeps the folder open for the chat and `alwaysFolder` for every chat.
 */
export type Decision =
  | "approve"
  | "alwaysAllow"
  | "allowFolder"
  | "alwaysFolder"
  | "allowApp"
  | "alwaysApp"
  | "branch"
  | "stay"
  | "deny";

/** Before the agent first uses a Mac app in a chat. */
export interface AppAsk {
  name: string;
  bundleId: string;
}

export type ConnectedAppId = "calendar" | "reminders" | "contacts";

/** One app on the Connect apps page. */
export interface ConnectedApp {
  app: ConnectedAppId;
  /** The person connected it here. */
  on: boolean;
  /** What macOS allows. */
  access: "notAsked" | "granted" | "denied";
  /** Its calendars or lists, once connected. */
  places: { name: string; account: string; writable: boolean }[];
}

export type WebAppId = "notion" | "linear" | "todoist" | "github" | "gmail" | "drive";

/** A web app the person signs in to with their browser. */
export interface WebApp {
  app: WebAppId;
  name: string;
  /** The person signed in here. */
  on: boolean;
  /** Its tools are ready to use. */
  ready: boolean;
  /** Why not, when it is on and isn't ready. */
  problem?: string | null;
  /** The sign-in ran out, so only signing in again helps. */
  signedOut: boolean;
  /** The app's page for choosing what Outrein may see there. */
  choose?: string | null;
  /** They haven't chosen anything there yet. */
  nothingChosen?: boolean;
}

/** What to type on the app's page to finish signing in. */
export interface SignInCode {
  app: WebAppId;
  code: string;
  url: string;
}

export interface ConnectedApps {
  supported: boolean;
  apps: ConnectedApp[];
  web: WebApp[];
}

/** What a call to a connected app would do, for the approval card. */
export interface ConnectAsk {
  app: ConnectedAppId | WebAppId;
  /** Such as "add an event to your calendar". */
  action: string;
  /** `was` is set for something that changes. */
  details: { label: string; value: string; was?: string }[];
  /** The emails a yes is about, when it is about many. `more` are not listed. */
  emails?: { list: { from: string; subject: string }[]; more: number };
  /** Something to know before saying yes. */
  caution?: string;
}

/** Emails a chat took out of the inbox. */
export interface MailMove {
  id: string;
  emails: number;
  /** To the trash, not the archive. */
  trash: boolean;
  /** It was undone. */
  back: boolean;
}

/** A running Mac app. */
export interface MacApp {
  name: string;
  bundleId: string;
  pid: number;
}

/** Settings › Agent & Tools › Computer use. */
export interface ComputerUseSettings {
  /** Offer ui_read and ui_click in chats. */
  enabled: boolean;
  /** Apps allowed in every chat. */
  apps: { bundleId: string; name: string }[];
  /** When an action asks first: every one, risky ones (typing, shortcuts, Send, Delete…), or none. */
  approve: "each" | "risky" | "none";
  /** Draw a frame and a "using" label around the app's window. */
  overlay: boolean;
  /** Offer ui_screenshot to models that can see. Needs Screen Recording. */
  screenshots: boolean;
  /** Add a screenshot with refs drawn on it to every ui_read. */
  marks: boolean;
  /** A vision model that finds things on screenshots for locate. Empty: none. */
  pointer: string;
  /** How the pointer model writes points. */
  pointerFormat: "auto" | "pixels" | "rel1000" | "unit";
}

export interface ComputerUseView {
  settings: ComputerUseSettings;
  /** Computer use works here (macOS). */
  supported: boolean;
  /** macOS has given Outrein Accessibility access. */
  trusted: boolean;
  /** macOS has given Outrein Screen Recording access. */
  screenTrusted: boolean;
  /** Open apps to pick from, without ones that can never be used. */
  apps: MacApp[];
}

/** Before the first edit on the default branch: make a branch, or stay. */
export interface BranchAsk {
  /** The branch the folder is on, such as main. */
  current: string;
  /** The branch the agent would make, such as outrein/fix-csv. */
  proposed: string;
  /** Uncommitted files, which come along to the new branch. */
  changed: number;
}

/** Settings › Agent & Tools › Git. */
export interface GitSettings {
  /** Git note, git tools and shell guardrails in git folders. */
  enabled: boolean;
  /** What happens on the first edit on main or master. */
  onMain: "ask" | "branch" | "stay";
  /** Added to every commit the agent makes. {model} becomes the chat's model. */
  trailer: string;
  /** Offer git_push and open_pull_request. */
  remote: boolean;
}

/** Phones that may follow along, and the invitation on screen if there is one. */
export interface PhoneStatus {
  on: boolean;
  mac: string;
  phones: { id: string; name: string; pairedAt: string; lastSeen: string; here: boolean }[];
  invitation: {
    link: string;
    /** The code's rows, "1" for a dark square. */
    code: string[];
    until: number;
    asking: { name: string; words: string } | null;
  } | null;
  trouble: string | null;
  /** Phones may come from other networks too, through `relay`, or the usual ones when it is empty. */
  away: boolean;
  /** This Mac doesn't fall asleep by itself while it is plugged in. */
  awake: boolean;
  relay: string;
  /** A phone on another network could come in right now. */
  reachable: boolean;
}

/** Whether phones may answer Claude Code and Codex, and start them, and what they did, newest first. */
export interface PhoneAnswers {
  on: boolean;
  starts: boolean;
  /** `did` is empty for an answer. `arrived` is false when the Mac can't tell. */
  said: { did: "" | "start" | "stop"; at: number; phone: string; who: string; title: string; yes: boolean; arrived: boolean }[];
}

/** Whether Tailscale is on this Mac, and whether a phone is signed in to the same account. */
export interface Tailscale {
  mac: "absent" | "off" | "on";
  phone: boolean;
}

export interface GitPractices {
  settings: GitSettings;
  /** The GitHub CLI was found, so pull requests can be offered. */
  gh: boolean;
}

/** A folder outside the chat's own that an allowed tool call needs. */
export interface FolderAsk {
  /** The first folder. */
  path: string;
  /** Every folder the ask opens: a shell command can need several. */
  paths: string[];
  /** Such as `~/code/breakout`, or several joined with commas. */
  display: string;
  /** `write`: the sandbox blocked a write. `use`: a file tool named a path there. */
  reason: "write" | "use";
}

/** A folder a chat may use besides its own. */
export interface FolderView {
  path: string;
  display: string;
  /** `chat` for one chat, `always` for every chat. */
  scope: "chat" | "always";
  exists: boolean;
}

/** A saved rule for shell commands, checked before the run_shell permission. */
export interface CommandRule {
  id: string;
  /** Glob pattern such as `npm test *`. `*` matches anything. */
  pattern: string;
  action: Permission;
  createdAt: string;
}

/** Extra context sent with an approval request for a shell command. */
export interface ApprovalHint {
  /** A starting pattern for saving a rule, such as `npm test *`. */
  suggestedPattern?: string;
  /** The ask rule that paused this command. */
  rule?: string;
  /** Why a hook asked for approval of this call. */
  hook?: string;
  /** Set when a subagent made the call. Its calls are not in the chat, so the card is drawn from this. */
  subagent?: SubagentAsk;
  /** Set when the call is allowed but needs a folder outside the chat's own. */
  folder?: FolderAsk;
  /** Why the git guardrails ask before this shell command. */
  gitSafety?: string;
  /** Set when the agent is about to change files on the default branch. */
  branch?: BranchAsk;
  /** Set before the agent first uses a Mac app in this chat. */
  app?: AppAsk;
  /** Set for a call to a connected app that needs a yes each time. */
  connect?: ConnectAsk;
}

export interface SubagentAsk {
  agent: string;
  call: ToolCall;
}

/** A helper the main agent can hand a task to with the delegate tool. */
export interface SubagentDef {
  /** What the main agent passes as `agent`: lowercase letters, digits, - and _. */
  name: string;
  /** Shown to the main agent, so it knows when to use this one. */
  description: string;
  instructions: string;
  /** "" for the chat's model, "fast" or "heavy" for the profile's routed models, or a backend::model key. */
  model: string;
  /** Tools it may call. Empty means every tool the main agent has, except delegate. */
  tools: string[];
  enabled: boolean;
}

export interface TranscriptOptions {
  /** Include tool calls and results. */
  includeTools: boolean;
  /** Longest tool result kept, in characters. 0 keeps them whole. */
  maxResultChars: number;
}

export interface Transcript {
  fileName: string;
  markdown: string;
}

export interface Skill {
  name: string;
  description: string;
  /** `library` (the app's skills folder), `workspace` (the chat's folder), `pack` (installed from GitHub) or `plugin`. */
  source: "library" | "workspace" | "pack" | "plugin";
  dir: string;
  /** Files in the skill's folder besides SKILL.md. */
  files: string[];
  enabled: boolean;
  /** `auto`: listed in the system prompt so the model can pick it. `manual`: only `/name` loads it. */
  invocation?: "auto" | "manual";
  /** The installed pack's id, for pack skills. */
  pack?: string | null;
  /** The installed plugin's id, for plugin skills and commands. */
  plugin?: string | null;
  /** What may not work as its author meant, for skills written for another agent. */
  notes?: string[];
}

export interface PackSource {
  owner: string;
  repo: string;
  gitRef: string | null;
  subpath: string;
}

/** An installed skill pack, as its pack.json records it. */
export interface PackManifest {
  id: string;
  name: string;
  description: string | null;
  author: string | null;
  url: string;
  source: PackSource;
  gitRef: string;
  sha: string;
  installedAt: string;
  skills: string[];
  available: string[];
}

/** One skill or command found in a pack before it is installed. */
export interface PackCandidate {
  name: string;
  description: string;
  path: string;
  kind: "skill" | "command";
  files: string[];
  bytes: number;
  notes: string[];
  scripts: string[];
  slashOnly: boolean;
  conflict: string | null;
  new: boolean;
  installed: boolean;
  selected: boolean;
}

export interface PackPreview {
  staging: string;
  id: string;
  name: string;
  description: string | null;
  author: string | null;
  url: string;
  source: PackSource;
  gitRef: string;
  sha: string;
  skills: PackCandidate[];
  skipped: string[];
  agents: number;
  /** The installed commit, when this preview is an update. */
  updateOf: string | null;
}

// ---------------------------------------------------------------- Plugins

/** Which layout a plugin was written in. */
export type PluginFormat = "agentPlugins" | "claude" | "openPlugin" | "folder";

export interface PluginSkill {
  name: string;
  description: string;
  path: string;
  kind: "skill" | "command";
  slashOnly: boolean;
  notes: string[];
}

/** An MCP server a plugin declares, as written. */
export interface PluginServer {
  name: string;
  command: string;
  args: string[];
  env: Record<string, string>;
  url: string | null;
  headers: Record<string, string>;
  /** The command line or URL, for people. */
  runs: string;
  /** Fetches code from a package registry when it starts (npx, uvx…). */
  downloads: boolean;
  /** Plugin settings it names, which can't be filled in yet. */
  needsSettings: string[];
  hash: string;
}

/** A helper agent a plugin brings (`agents/*.md`). */
export interface PluginAgent {
  name: string;
  description: string;
  path: string;
  /** As written: haiku, sonnet, opus, inherit, a model id, or empty. */
  model: string;
  /** As written, in the other agent's tool names. Empty: every tool. */
  tools: string[];
  notes: string[];
}

/** A hook a plugin declares, in Claude Code's format. */
export interface PluginHook {
  /** Claude's event name, such as PreToolUse. */
  event: string;
  /** The event it runs on here, or null when it won't run here. */
  runsOn: HookEvent | null;
  matcher: string;
  command: string;
  timeoutSecs: number;
}

/** One setting a plugin asks for (`userConfig` in its manifest). */
export interface PluginConfigField {
  key: string;
  kind: "string" | "number" | "boolean" | "directory" | "file";
  title: string;
  description: string;
  required: boolean;
  default: unknown;
  /** For a string: the values it may take. */
  options: string[];
  /** For a string: a list of strings. */
  multiple: boolean;
  /** Kept in the Keychain, masked, never shown to a model. */
  sensitive: boolean;
  min: number | null;
  max: number | null;
}

/** Setting values as sent and saved: text, numbers, on/off or lists. */
export type PluginConfig = Record<string, unknown>;

export interface Plugin {
  name: string;
  displayName: string | null;
  version: string | null;
  description: string | null;
  author: string | null;
  homepage: string | null;
  repository: string | null;
  format: PluginFormat;
  skills: PluginSkill[];
  servers: PluginServer[];
  userConfig: PluginConfigField[];
  agents: PluginAgent[];
  hooks: PluginHook[];
  /** Panels it adds. */
  panels?: PluginPanel[];
  /** Hash of the hooks that run here; empty when none do. */
  hooksHash: string;
  unsupported: string[];
  problems: string[];
}

export type PluginOrigin =
  | { kind: "github"; source: PackSource; url: string; gitRef: string; sha: string }
  | { kind: "local"; path: string };

export interface InstalledPlugin {
  id: string;
  name: string;
  origin: PluginOrigin;
  installedAt: string;
  enabled: boolean;
  skillsOn: boolean;
  servers: { name: string; hash: string }[];
  /** Plain settings. Secret ones live in the Keychain. */
  config: PluginConfig;
  /** Secret settings saved in the Keychain (names only). */
  secrets: string[];
  /** Its helper agents load (when Subagents are on). */
  agentsOn: boolean;
  /** The hooks hash the person approved. */
  hooks: string | null;
  /** `plugin@marketplace`, when installed from a marketplace. */
  marketplace?: string | null;
  /** Where it is on. Missing means everywhere. */
  scope?: PluginScope;
}

/** Where an enabled plugin is on. Projects by id. A chat in no project counts for `everywhere` and `except` only. */
export type PluginScope =
  | { mode: "everywhere" }
  | { mode: "only"; projects: string[] }
  | { mode: "except"; projects: string[] };

/** The plugin is on in this project (null: a chat in no project). Mirrors plugins.rs Scope::allows. */
export function scopeAllows(scope: PluginScope | undefined, project: string | null): boolean {
  if (!scope || scope.mode === "everywhere") return true;
  const listed = project !== null && scope.projects.includes(project);
  return scope.mode === "only" ? listed : !listed;
}

/** What a plugin adds to each request where it is on, in estimated tokens. */
export interface PluginCost {
  tools: number;
  toolTokens: number;
  /** Skills listed in the system prompt; manual ones cost nothing. */
  skills: number;
  skillTokens: number;
  agents: number;
  agentTokens: number;
  total: number;
}

/** The plugins' share of one place's requests. */
export interface PluginBudget {
  project: string | null;
  window: number;
  /** Every tool a request there carries. */
  tools: number;
  pluginTools: number;
  pluginTokens: number;
  /** Plugins on there, costliest first. */
  plugins: { id: string; name: string; cost: PluginCost }[];
  /** Why it's too much, or null. */
  warning: string | null;
}

/** A plugin the project folder's `.claude/settings.json` asks for. Only ever offered. */
export interface PluginSuggestion {
  key: string;
  name: string;
  marketplace: string | null;
  /** The installed plugin it matches. */
  installed: string | null;
  onHere: boolean;
  marketKnown: boolean;
  /** Where the folder says the marketplace lives. */
  marketSource: string | null;
}

/** A panel a plugin adds (`extensions."com.outrein".panels`). */
export interface PluginPanel {
  id: string;
  title: string;
  /** Its HTML file, relative to the plugin folder. */
  entry: string;
}

/** A panel someone can open where they are. */
export interface PanelEntry extends PluginPanel {
  plugin: string;
  pluginName: string;
}

export interface PluginServerView extends PluginServer {
  on: boolean;
  /** Approved once, but what it runs changed since. */
  changed: boolean;
  status: McpStatus;
  stderr: string[];
  tools: string[];
  /** Settings it names that have no value yet: it stays stopped until set. */
  missing: string[];
}

export interface PluginView {
  installed: InstalledPlugin;
  /** What the folder holds now. Null when it can't be read. */
  plugin: Plugin | null;
  error: string | null;
  servers: PluginServerView[];
  /** Its hooks are approved for what they run now. */
  hooksOn: boolean;
  /** Its hooks were approved but changed since, so they don't run. */
  hooksChanged: boolean;
  /** A newer commit the daily check found. */
  update?: string | null;
  /** What it adds to each request where it's on. */
  cost?: PluginCost;
}

export interface PluginPreview {
  staging: string | null;
  local: string | null;
  id: string;
  plugin: Plugin;
  url: string | null;
  source: PackSource | null;
  gitRef: string | null;
  sha: string | null;
  skipped: string[];
  updateOf: string | null;
  serversOn: string[];
  /** Hooks were on before and haven't changed. */
  hooksOn: boolean;
  /** `plugin@marketplace`, when picked from a marketplace. */
  marketplace?: string | null;
  conflict: string | null;
  /** Settings saved by the install this replaces, to fill the form. */
  savedConfig: PluginConfig;
  /** Secret settings already in the Keychain. */
  savedSecrets: string[];
}

export interface PluginChoice {
  skills: boolean;
  servers: string[];
  /** Load its helper agents. */
  agents: boolean;
  /** Run its hooks. */
  hooks: boolean;
  /** `plugin@marketplace` it was picked from. */
  marketplace?: string | null;
  /** A secret left empty keeps the saved one. */
  config: PluginConfig;
  /** Where it is on. Left out: as before for an update, everywhere for a new one. */
  scope?: PluginScope | null;
}

export type MarketOrigin =
  | { kind: "github"; source: PackSource; gitRef: string; sha: string; path: string }
  | { kind: "local"; path: string }
  | { kind: "url"; url: string };

/** One plugin a marketplace lists. */
export interface MarketEntry {
  name: string;
  displayName: string | null;
  description: string | null;
  version: string | null;
  category: string | null;
  tags: string[];
  author: string | null;
  homepage: string | null;
  source: unknown;
  /** Where it comes from, for people. */
  from: string;
  /** Why it can't be installed here, if it can't. */
  whyNot: string | null;
  /** What it brings, when known: `connector`, `skills`, `agents`, `hooks`. */
  kinds?: string[];
}

export interface Marketplace {
  name: string;
  description: string | null;
  owner: string | null;
  origin: MarketOrigin;
  input: string;
  addedAt: string;
  refreshedAt: string;
  pluginRoot: string;
  plugins: MarketEntry[];
  problems: string[];
}

export interface PluginUpdates {
  checkedAt: string;
  available: Record<string, string>;
  failed: Record<string, string>;
}

export interface TriedServer {
  tools: { name: string; description: string }[];
  error: string | null;
  stderr: string[];
}

// ---------------------------------------------------------------- Sleep mode

/** Sleep settings, saved under the `sleep` setting. */
export interface SleepSettings {
  model: string;
  verifyModel: string;
  /** A smaller, faster model that digests chats. Empty uses `model`. */
  digestModel: string;
  /** Ollama embedding model to fold repeats and match known facts. Empty picks an installed one; "off" uses none. */
  embedModel: string;
  /** 0 means no limit. */
  maxMinutes: number;
  onlyOnAc: boolean;
  windDownMinutes: number;
  firstNightDays: number;
  /** "direct" files facts into wiki-enabled projects; "propose" holds them all. */
  wikiWrites: "direct" | "propose";
  excludedChats: string[];
  excludedProjects: string[];
  includeScratch: boolean;
  /** Sleep at scheduleTime on scheduleDays. */
  schedule: boolean;
  /** Local time, HH:MM. */
  scheduleTime: string;
  /** 0 = Sunday. */
  scheduleDays: number[];
  /** Sleep after idleMinutes with no use of the app. */
  idle: boolean;
  idleMinutes: number;
}

export type SleepState = "awake" | "drowsy" | "asleep" | "waking";
export type SleepStage = "settle" | "recheck" | "sort" | "embed" | "consolidate" | "verify" | "file" | "wake";

export interface StageSpan {
  stage: SleepStage | string;
  startedAt: string;
  endedAt: string | null;
}

/** A project star in the night sky, sized by its chats. */
export interface SkyProject {
  id: string;
  name: string;
  chats: number;
}

/** What the app is doing now. The `sleep-state` event sends it on each change. */
export interface SleepStatus {
  state: SleepState;
  nightId: string | null;
  startedAt: string | null;
  stage: SleepStage | string | null;
  detail: string | null;
  n: number | null;
  of: number | null;
  hypnogram: StageSpan[];
  projects: SkyProject[];
  /** Chats still running while drowsy. */
  waitingFor: number;
  lastNight: string | null;
  note: string | null;
}

export interface StartSleep {
  model?: string;
  maxMinutes?: number;
  projects?: string[];
  /** Sleep now, without waiting for running chats. */
  force?: boolean;
  allowBattery?: boolean;
  trigger?: string;
  since?: string;
}

export interface NightSummary {
  id: string;
  startedAt: string;
  endedAt: string | null;
  trigger: string;
  /** running | done | woken | failed | skipped */
  status: string;
  model: string;
  summary: string;
  error: string | null;
  pending: number;
  seen: boolean;
  /** Chats this run read, when the saved report has stats. */
  chats?: number | null;
  messages?: number | null;
  items?: number | null;
}

export interface SourceChat {
  id: string;
  title: string;
  date: string;
}

/** One thing a night learned: a memory change to review, or a wiki fact. */
export interface SleepProposal {
  id: string;
  nightId: string;
  target: "memory" | "wiki" | string;
  /** memory: add | update | merge | retire. wiki: create | append. */
  op: string;
  projectId: string | null;
  /** pending | kept | edited | rejected | wrong | held | applied */
  status: string;
  text: string;
  page: string | null;
  title: string | null;
  reason: string | null;
  verdict: string | null;
  error: string | null;
  memories: { id: string; text: string | null }[];
  chats: SourceChat[];
  sources: string[];
}

export interface WikiWrite {
  projectId: string;
  path: string;
  existed: boolean;
  undone: boolean;
}

export interface NightStats {
  chats?: number;
  messages?: number;
  chunks?: number;
  items?: number;
  redactions?: number;
  /** Messages already read on an earlier night. */
  skippedMessages?: number;
  /** Items folded into a near-identical one. */
  deduped?: number;
  /** Known facts seen again. */
  confirmed?: number;
  /** Items that repeated a fact already retired as no longer true. */
  retiredRepeats?: number;
  /** Known facts checked again because their files changed. */
  rechecked?: number;
  /** Known facts found out of date. */
  outdated?: number;
}

export interface NightApplied {
  memoryProposals?: number;
  pagesCreated?: number;
  pagesUpdated?: number;
  factsFiled?: number;
  held?: number;
  factsNew?: number;
  factsConfirmed?: number;
  factsSuperseded?: number;
  factsOutdated?: number;
  factsFaded?: number;
  linesStruck?: number;
}

export interface NightDetail {
  night: NightSummary;
  since: string | null;
  stages: StageSpan[];
  stats: NightStats | null;
  applied: NightApplied | null;
  dropped: number;
  proposals: SleepProposal[];
  writes: WikiWrite[];
  /** Project id → name. */
  projects: Record<string, string>;
}

/** One point on a night's map in the Dream Journal. */
export interface MapNode {
  id: string;
  kind: "you" | "project" | "chat" | "page" | "fact" | "memory" | "known" | "old-memory";
  label: string;
  projectId: string | null;
  status: string | null;
  /** A chat id for chats, a proposal id for facts and memories. */
  refId: string | null;
  /** Read or learned this night, rather than known before. */
  tonight: boolean;
}

/** A thread between two points: where a thing came from, or what it echoes. */
export interface MapLink {
  source: string;
  target: string;
  kind: "from" | "filed" | "in" | "about" | "changes" | "echo" | "bridge";
  /** 0..1, how alike, for echoes and bridges. */
  strength: number;
}

export interface DreamMap {
  nodes: MapNode[];
  links: MapLink[];
  projects: Record<string, string>;
}

export type SleepDecision = "keep" | "edit" | "reject" | "wrong";

export interface PackUpdateCheck {
  id: string;
  current: string;
  latest: string;
  upToDate: boolean;
}

/** One page as the wiki's index lists it. */
export interface WikiPage {
  path: string;
  title: string;
  summary: string;
  category: string;
}

/** A project's wiki: pages the agent writes, sources the person adds. */
export interface WikiInfo {
  enabled: boolean;
  dir: string;
  pages: WikiPage[];
  sources: string[];
  /** Latest log headings, newest first, such as `[2026-12-14] create | pages/overview.md — …`. */
  log: string[];
  schema: string;
}

export interface SkillSettings {
  enabled: boolean;
  libraryDir: string;
  skills: Skill[];
  packs?: PackManifest[];
}

export interface SubagentSettings {
  /** The master switch: off keeps the delegate tool away from the model. */
  enabled: boolean;
  agents: SubagentDef[];
}

/** When a lifecycle hook runs. */
export type HookEvent = "turnStart" | "preToolUse" | "postToolUse" | "turnStop";

/** A user-configured shell command run at a point in each turn. */
export interface Hook {
  id: string;
  event: HookEvent;
  /** Tool-name globs split on `|`, for tool events. Empty matches every tool. */
  matcher: string;
  command: string;
  timeoutSecs: number;
  enabled: boolean;
  createdAt: string;
}

export interface HookSettings {
  /** The master switch for every hook. */
  enabled: boolean;
  hooks: Hook[];
}

export interface HookDraft {
  id?: string;
  event: HookEvent;
  matcher: string;
  command: string;
  timeoutSecs?: number;
  enabled?: boolean;
}

/** What a hook did with a sample event, from the Test button. */
export interface HookTestResult {
  input: string;
  title: string;
  body: string;
}

export interface Message {
  id: string;
  conversationId: string;
  role: "user" | "assistant" | "system" | "tool";
  content: string;
  model: string | null;
  createdAt: string;
  toolCalls: ToolCall[] | null;
  toolCallId: string | null;
  toolName: string | null;
  toolOk: boolean | null;
  /** `fast` or `heavy` when a profile routed this step. */
  route?: "fast" | "heavy" | null;
  /** Token probabilities for an assistant reply. Absent on older messages. */
  tokens?: TokenLens | null;
  /** Images the user attached, as bare base64. */
  images?: string[] | null;
  /** Files the user attached, with the text read from them. */
  attachments?: Attachment[] | null;
  /** The assistant that wrote this reply, as it was named then. Absent when none was picked. */
  speaker?: { id: string; name: string } | null;
}

/** A PDF, text or code file attached to a message. The model reads `text`. */
export interface Attachment {
  name: string;
  /** `folder` (a map of what is in it) and `recipe` only come from `@` mentions. */
  kind: "pdf" | "text" | "folder" | "recipe";
  /** The file's size in bytes. */
  size: number;
  text: string;
  pages?: number | null;
  /** True when the text was cut because the file is very long. */
  truncated?: boolean;
  /** Project files only: kept in the library for search, not pasted into every chat. */
  unpinned?: boolean;
  /** How the message names it, `@` included, when it was mentioned rather than attached. */
  mention?: string | null;
  /** Where a mentioned file or folder is, as the file tools take it. */
  path?: string | null;
}

/** A file or folder found for the `@` menu. A folder's path ends with `/`. */
export interface MentionHit {
  kind: "file" | "folder";
  name: string;
  path: string;
}

export type VisionMode = "auto" | "on" | "off";

/** Whether a model can read images, and where that answer came from. */
export interface Vision {
  supported: boolean;
  /** `server`: Ollama lists vision. `name`: guessed from the name. `setting`: the user chose. */
  source: "server" | "name" | "setting";
  mode: VisionMode;
}

export interface RunCompletion {
  execution: "finished" | "incomplete" | "cancelled" | "failed";
  verification: { status: "notRun" | "passed" | "failed" | "blocked"; command: string | null };
  reason: string | null;
}

/** How much Auto minds a poor answer against waiting for a better model. */
export type AutoCare = "quick" | "balanced" | "careful";

/** One model as Auto saw it. The numbers are null when it was ruled out. */
export interface AutoConsidered {
  key: string;
  name: string;
  loaded: boolean;
  /** Job kits say how good it is. Otherwise its size does, which is a guess. */
  tested: boolean;
  /** Why it was ruled out. */
  out: string | null;
  waitSeconds: number | null;
  workSeconds: number | null;
  /** Chance of a good answer, 0 to 1. */
  chance: number | null;
  totalSeconds: number | null;
}

/** The model Pip picked for a message, and why. */
export interface AutoPick {
  messageId: string;
  model: string;
  name: string;
  /** The model the chat was on, when this is another one. */
  fromName: string | null;
  reason: "kept" | "loaded" | "sees" | "longer" | "gone" | "better" | "soonest" | "only";
  text: string;
  /** About how long it takes to load. Null when it is in memory. */
  loadSeconds: number | null;
  care: AutoCare;
  /** The best first, then those ruled out. */
  considered: AutoConsidered[];
}

export type ChatEvent =
  | { event: "started"; data: { userMessage: Message } }
  | { event: "autoPicked"; data: { pick: AutoPick } }
  | { event: "delta"; data: { text: string } }
  | { event: "thinkDelta"; data: { text: string } }
  | { event: "context"; data: ContextUsage }
  | { event: "step"; data: { model: string; route: string; reason: string } }
  | { event: "assistant"; data: { message: Message } }
  /** The self-check fixed the answer: the same message, with its new text. */
  | { event: "revised"; data: { message: Message } }
  | { event: "approvalNeeded"; data: { callId: string } & ApprovalHint }
  | { event: "toolResult"; data: { message: Message } }
  | { event: "notice"; data: { text: string } }
  | { event: "verification"; data: { verification: RunCompletion["verification"] } }
  /** The turn used its tool-step limit without a final answer, or `stuck` says why the guard stopped it. */
  | { event: "stepLimit"; data: { steps: number; stuck?: Stuck } }
  /** A bigger installed model could do better. The chat asks before switching. */
  | { event: "handoff"; data: { handoff: Handoff } }
  /** What a cloud provider charged for one step. */
  | { event: "cost"; data: { dollars: number } }
  | { event: "changesetReady"; data: { review: ChangesetView } }
  | { event: "changesetResolved"; data: { review: ChangesetView } }
  | { event: "planReady"; data: { plan: PlanView } }
  | { event: "planResolved"; data: { plan: PlanView } }
  | { event: "suggesting"; data?: undefined }
  | { event: "suggestion"; data: { suggestion: NextStepSuggestion } }
  | { event: "finished"; data: { tokensPerSecond: number | null; cancelled: boolean; completion?: RunCompletion } };

/** What the loop and stall guard saw (guard.rs). */
export type StuckKind = "repeat" | "similar" | "circle" | "failing" | "malformed" | "runaway";

/** Why the guard stopped a turn, in a plain sentence. */
export interface Stuck {
  kind: StuckKind;
  text: string;
}

/** A bigger installed model that fits, and why it might do better. Nothing switches without a yes. */
export interface Handoff {
  id: string;
  /** `stuck`: the guard stopped the turn. `weak`: the turn needed something this model measured as weak at. */
  cause: "stuck" | "weak";
  from: string;
  to: string;
  toName: string;
  reason: string;
  detail: string;
  /** Sending this one job to the cloud. The only offer when `to` is the same model. */
  cloud?: CloudOffer | null;
}

export interface HandoffSettings {
  /** Goals and headless runs may carry on with a bigger model when stuck. */
  unattended: boolean;
}

/** A next message offered in the composer when a turn ends. Never sent on its own. */
export interface NextStepSuggestion {
  text: string;
  /** How the answer measured up against the prompt, in a sentence. */
  summary?: string;
  /** "built-in" for the next-step hook, "hook" for a shell turn-stop hook. */
  source: "built-in" | "hook";
}

/** The built-in next-step hook. `model` is empty for the chat's own model. */
export interface NextStepSettings {
  enabled: boolean;
  model: string;
}

export type GoalStatus =
  | "ready"
  | "running"
  | "passed"
  | "stopped"
  | "budget"
  | "stuck"
  | "failed"
  | "merged"
  | "discarded";

/** What the person asks for when they start a goal. */
export interface GoalSpec {
  objective: string;
  /** Exits 0 once the goal is met. */
  checkCommand: string;
  setupCommand?: string | null;
  maxTurns: number;
  maxMinutes: number;
  maxTokens?: number | null;
  stuckTurns: number;
  checkTimeoutSecs: number;
  planFirst: boolean;
  /** Once the check passes, take one more turn to review the change. */
  selfReview?: boolean;
  /** Tool calls set to Ask run as if approved. */
  allowAsk: boolean;
  worktree: boolean;
  /** Work on this folder instead of the chat's; the chat moves to it. */
  folder?: string | null;
}

/** One turn and the check after it. Turn 0 is the baseline check. */
export interface GoalProgress {
  turn: number;
  at: string;
  checkPassed: boolean;
  checkCode: string;
  checkTail: string;
  checkFingerprint: string;
  checkSeconds: number;
  filesChanged: number;
  commit?: string;
  note: string;
  tokens: number;
  seconds: number;
  traceId?: string;
  /** The turn in which the model reviewed its own change. */
  review?: boolean;
  error?: string;
}

export interface Goal {
  id: string;
  conversationId: string;
  spec: GoalSpec;
  status: GoalStatus;
  reason?: string;
  /** `setup`, `working`, `reviewing` or `checking` while running. */
  phase?: string;
  workspace: string;
  repoRoot?: string;
  origin?: string;
  branch?: string;
  baseBranch?: string;
  baseSha?: string;
  commits: boolean;
  turns: number;
  turnLimit: number;
  tokens: number;
  elapsedSecs: number;
  setupDone: boolean;
  plan?: string;
  progress: GoalProgress[];
  /** The end of a failed setup command's output. */
  setupOutput?: string;
  mergedSha?: string;
  createdAt: string;
  updatedAt: string;
}

export interface GoalDiff {
  stat: string;
  patch: string;
  truncated: boolean;
}

/** A folder a goal could work on. */
export interface GoalFolderChoice {
  path: string;
  /** Where it comes from: the chat's folder, its project's, or one it may use. */
  source: "chat" | "project" | "allowed";
  /** Why it is recommended, when it is. */
  reason?: string;
  recommended: boolean;
}

export interface GoalFolderChoices {
  choices: GoalFolderChoice[];
  projectId?: string;
  projectName?: string;
  projectFolder?: string;
  /** The earlier goal's worktree the chat still sits in, when it does. */
  leftWorktree?: string;
}

export interface GoalSuggestions {
  isRepo: boolean;
  branch: string | null;
  /** The folder the checks and setup come from. */
  folder?: string;
  /** The repository the goal branches, when the folder sits inside a bigger one. */
  repoRoot?: string | null;
  checks: string[];
  setup: string | null;
  /** Packages are installed already, so working in place needs no setup. */
  installed?: boolean;
}

/** A goal run streams the chat events of each turn plus goal updates. */
export type GoalEvent = ChatEvent | { event: "goal"; data: Goal };

export type PlanStatus = "pending" | "approved" | "edited" | "revise" | "rejected";

/** A plan the model proposed in plan mode. */
export interface PlanView {
  id: string;
  plan: string;
  status: PlanStatus;
  /** Planning round, from 1. Each revision adds one. */
  round: number;
}

export type PlanDecision =
  | { action: "approve"; plan: string }
  | { action: "revise"; feedback: string }
  | { action: "reject" };

export interface DiffHunk {
  index: number;
  header: string;
  body: string;
  additions: number;
  deletions: number;
}

export interface ChangesetFile {
  path: string;
  existed: boolean;
  status: string;
  binary: boolean;
  deleted: boolean;
  additions: number;
  deletions: number;
  hunks: DiffHunk[];
  unified: string;
}

export interface ChangesetView {
  id: string;
  conversationId: string | null;
  messageId: string | null;
  workspace: string;
  source: string;
  status: string;
  additions: number;
  deletions: number;
  files: ChangesetFile[];
  verifyCommand: string | null;
  verifyOk: boolean | null;
  verifyOutput: string | null;
  feedback: string | null;
  /** Short id of the commit made when the changes were applied. */
  commitSha?: string | null;
  /** Why the commit on apply failed. The files were still written. */
  commitError?: string | null;
}

export interface FileChoice {
  path: string;
  applyHunks: number[];
}

export interface ChangesetDecision {
  files: FileChoice[];
  /** Commit the applied files with this message, when the workspace is a git repository. */
  commitMessage?: string | null;
}

export interface GitInfo {
  isRepo: boolean;
  root: string | null;
  branch: string | null;
  /** True when the folder is a linked worktree, not the main checkout. */
  isWorktree: boolean;
  mainRoot: string | null;
  /** Files with uncommitted changes. */
  changed: number;
}

export interface Worktree {
  path: string;
  branch: string;
}

export interface BakeoffRun {
  id: string;
  model: string;
  ordinal: number;
  verifyOk: boolean | null;
  steps: number;
  toolCalls: number;
  additions: number;
  deletions: number;
  tokensPerSecond: number | null;
  wallMs: number;
  errors: number;
  jsonRepairs: number;
  diff: string;
  error: string | null;
}

export interface BakeoffDetail {
  id: string;
  prompt: string;
  workspace: string;
  profileId: string | null;
  createdAt: string;
  runs: BakeoffRun[];
  estimate?: CostEstimate | null;
}

export type BakeoffEvent =
  | { event: "started"; data: { bakeoffId: string; total: number; jobId: string } }
  | { event: "runStarted"; data: { model: string; index: number; total: number } }
  | { event: "runFinished"; data: { run: BakeoffRun } }
  | { event: "finished"; data: { bakeoff: BakeoffDetail } };

export interface Explainer {
  id: string;
  title: string;
  body: string;
}

export interface ModelCard {
  id: string;
  source: string;
  name: string;
  publisher: string | null;
  family: string | null;
  parameterLabel: string | null;
  quantization: string | null;
  downloads: number | null;
  likes: number | null;
  fit: VramFit | null;
  installed: boolean;
  pipeline: string | null;
  blurb: string;
  /** Weight file size, shown as a number rather than inside the blurb. */
  sizeBytes: number | null;
  contextLength: number | null;
  toolCalling: string | null;
  /** True when the model can read images; null when nothing says either way. */
  vision?: boolean | null;
  /** What the publisher says the model is for, when the card has one. */
  purpose: string | null;
  /** When the model was last pulled or updated, for the Recent sort. */
  updatedAt: string | null;
}

export interface BenchmarkClaim {
  name: string;
  score: string;
  source: string;
  excerpt: string;
}

export interface GgufFile {
  filename: string;
  size: number | null;
  quant: string;
}

export interface QuantEstimate {
  quant: string;
  bytes: number;
  fit: VramFit | null;
}

export interface GgufVariant {
  id: string;
  publisher: string | null;
  pullName: string;
  quant: string;
  sizeBytes: number | null;
  fit: VramFit | null;
  files: GgufFile[];
}

export interface SourceLink {
  label: string;
  url: string;
}

export interface ModelProfile {
  id: string;
  source: string;
  name: string;
  publisher: string | null;
  family: string | null;
  architecture: string | null;
  parameterCount: number | null;
  parameterLabel: string | null;
  contextLength: number | null;
  quantization: string | null;
  quantizationNote: string;
  license: string | null;
  chatTemplate: string | null;
  toolCalling: string;
  toolCallingNote: string;
  vision?: boolean;
  visionNote?: string;
  vramBytes: number | null;
  fit: VramFit | null;
  fitNote: string;
  benchmarks: BenchmarkClaim[];
  links: SourceLink[];
  summary: string;
  modelfile: string | null;
  parameters: string | null;
  gguf: GgufFile[];
  downloads: number | null;
  likes: number | null;
  baseModel: string | null;
  tags: string[];
  pullName: string | null;
  installed: boolean;
  readmeExcerpt: string | null;
  pipeline: string | null;
  cached: boolean;
  explainers: Explainer[];
  /** False when this repo has no GGUF file Ollama can install. */
  pullable: boolean;
  pullNote: string | null;
  quantEstimates: QuantEstimate[];
  variants: GgufVariant[];
  variantsNote: string | null;
}

export interface SpecRow {
  key: string;
  label: string;
  values: string[];
  differs: boolean;
}

/** One new open-weight release, from a lab on the watchlist or Hub trending. */
export interface Release {
  /** Opens the model card: `hf:<repo>`. */
  id: string;
  repo: string;
  publisher: string;
  name: string;
  releasedAt: string;
  /** coding, reasoning, vision, small. */
  kinds: string[];
  parameterLabel: string | null;
  estimateBytes: number | null;
  fit: VramFit | null;
  downloads: number | null;
  likes: number | null;
  trending: boolean;
  community: boolean;
  license: string | null;
  source: "huggingface" | "ollama";
  /** One line on what it is for, from the model card or Ollama's blurb. */
  summary: string | null;
  /** Ollama library models: the name `ollama pull` takes, before a size tag. */
  pullName: string | null;
  /** Ollama library size tags, such as "8b". */
  sizes: string[];
  url: string;
  /** uncensored, merge, finetune, base, instruct, tools. */
  flags: string[];
  /** Ways to run it on a Mac that were found: gguf, mlx, ollama. */
  formats: string[];
  formatsChecked: boolean;
  /** Needs more than this Mac has for models at Q4_K_M, with cache. */
  tooBig: boolean;
  /** Runs on this Mac and ranks among the picks. Only these are featured. */
  featured: boolean;
  score: number;
  /** One line on why it is or is not featured. */
  vetting: string | null;
}

export interface ReleaseFeed {
  releases: Release[];
  fetchedAt: string;
  fromCache: boolean;
  failed: string[];
  detectedVramGb: number | null;
  /** The memory picks must fit in, in GB. */
  vetBudgetGb: number;
  /** True when this Mac's memory is unknown and a typical 64 GB Mac stood in. */
  vetBudgetTypical: boolean;
}

export type HubSort = "recommended" | "trending" | "downloads" | "likes" | "newest";
export type Capability = "tools" | "vision" | "reasoning" | "coding";

/** One GGUF repo in the model hub, sized and vetted for this Mac (modelhub.rs). */
export interface HubRow {
  /** Opens the model card: `hf:<repo>`. */
  id: string;
  repo: string;
  /** The repo name without its `-GGUF` ending. */
  name: string;
  publisher: string;
  baseModel: string | null;
  downloads: number | null;
  likes: number | null;
  createdAt: string | null;
  license: string | null;
  parameterLabel: string | null;
  contextLength: number | null;
  /** Weights at Q4_K_M, estimated from the parameter count. */
  estimateBytes: number | null;
  fit: VramFit | null;
  /** Needs more than this Mac has at Q4_K_M, with cache. */
  tooBig: boolean;
  capabilities: Capability[];
  /** uncensored, merge, finetune, base, instruct, tools. */
  flags: string[];
  installed: boolean;
  featured: boolean;
  /** One line on why it is or is not a pick for this Mac. */
  vetting: string | null;
}

export interface HubPage {
  rows: HubRow[];
  fromCache: boolean;
  /** The memory a model must fit in, in GB. */
  budgetGb: number;
  /** True when this Mac's memory is unknown and a typical 64 GB Mac stood in. */
  budgetTypical: boolean;
}

export interface ExplorePage {
  installed: ModelCard[];
  explainers: Explainer[];
  detectedVramGb: number | null;
}

export interface ProjectDraft {
  name: string;
  instructions: string;
  /** The folder new chats in the project start in. */
  workspace: string | null;
  /** The model new chats in the project start with. */
  model: string | null;
  /** Reference files every chat in the project reads. */
  files: Attachment[];
  /** What the person is trying to get done. Every chat reads it. */
  goal: string;
}

/** A proposed short project name (shortname.rs). */
export interface ShortName {
  name: string;
  source: "model" | "repaired" | "line" | "heuristic";
}

export type ThreadState = "draft" | "queued" | "working" | "review" | "done" | "failed" | "stopped";

/** How the person wants a project run (desk.rs Style). */
export interface ProjectStyle {
  /** The project chat (coordinator) is on. Off by default. */
  coordinator: boolean;
  checkIn: "rarely" | "matters" | "often";
  newThreads: "ask" | "helps" | "freely";
  updates: "brief" | "normal" | "detailed";
}

export const DEFAULT_STYLE: ProjectStyle = { coordinator: false, checkIn: "matters", newThreads: "helps", updates: "normal" };

/** One of the five honing questions (charter.rs). */
export interface CharterQuestion {
  slot: string;
  text: string;
  hint: string;
}

/** A metric the fitness harness knows how to measure. */
export interface MetricKind {
  id: string;
  label: string;
  how: string;
  perModel: boolean;
}

export interface CharterMenu {
  questions: CharterQuestion[];
  metrics: MetricKind[];
  lanes: { id: string; what: string; targets: ("outrein" | "project")[] }[];
  alwaysOffLimits: string[];
}

/** A command that measures your own project (`charter::ProjectCommand`). */
export interface ProjectCommand {
  /** Used in metric and gate ids as `cmd:<id>`. */
  id: string;
  name: string;
  run: string;
  /** A regular expression whose first capture is a number, or "". */
  pattern: string;
  better: "higher" | "lower";
  timeoutMin: number;
  /** Runs per measurement, 1-5; over 1 the middle reading counts and a number only moves when the runs don't overlap. */
  repeat?: number;
  /** Held out: never shown to the worker, never an item's check. */
  hidden?: boolean;
}

/** What Find Commands saw in the project's folder. */
export interface DetectedCommands {
  target: "outrein" | "project";
  setup: string;
  commands: ProjectCommand[];
  foundIn: string[];
}

export interface CommandResult {
  id: string;
  name: string;
  run: string;
  passed: boolean;
  exit: number | null;
  seconds: number;
  value: number | null;
  timedOut: boolean;
  tail: string;
  /** Every reading, when it ran more than once. */
  values?: number[];
}

/** Measure Now's result: the charter's commands on main (`ratchet_project::Measurement`). */
export interface Measurement {
  projectId: string;
  base: string;
  sha: string;
  at: string;
  setup: CommandResult | null;
  results: CommandResult[];
  seconds: number;
}

export interface CharterMetric {
  id: string;
  model: string | null;
  note: string;
  primary: boolean;
}

/** What a self-improvement run works toward, and under which rules. */
export interface Charter {
  /** "project": judged by `commands`. "outrein" (or "" in old charters): judged by the bench. */
  target: "outrein" | "project" | "";
  setup: string;
  commands: ProjectCommand[];
  mission: string;
  audience: string;
  metrics: CharterMetric[];
  /** Metric ids or shell commands that must never get worse. */
  gates: string[];
  offLimits: string[];
  nonGoals: string[];
  lanes: string[];
  budget: { hoursPerNight: number; nights: number[]; acOnly: boolean; diskGb: number; models: string[] };
  review: { mode: "branch" | "draftPr"; pauseAfter: number };
}

export interface CharterFlag {
  level: "error" | "warn";
  text: string;
}

/** A project's self-improvement setup: the honing interview, then the charter. */
export interface Ratchet {
  projectId: string;
  state: "interview" | "draft" | "approved";
  interview: { rough: string; answers: string[]; suggestions: string[][] };
  charter: Charter | null;
  flags: CharterFlag[];
  version: number;
  approvedVersion: number | null;
  approvedAt: string | null;
  draftedBy: "model" | "repaired" | "answers" | null;
  updatedAt: string;
}

export type BacklogState = "proposed" | "approved" | "blocked" | "parked" | "dropped" | "done";
export type BacklogAction = "approve" | "park" | "drop" | "reopen" | "top" | "up" | "down";

/** One thing the self-improvement loop could work on. */
export interface BacklogItem {
  id: string;
  projectId: string;
  dedupe: string;
  title: string;
  lane: string;
  why: string;
  /** A command that fails now and should pass after. */
  check: string;
  target: string | null;
  files: string[];
  size: "S" | "M" | "L";
  source: "repairs" | "bench" | "goals" | "commands" | "model" | "lab" | "person";
  model: string | null;
  evidence: number;
  state: BacklogState;
  rank: number;
  moved: boolean;
  /** Why it is blocked, parked, dropped or back. */
  note: string | null;
  /** Set on a suggestion about a model's settings, which belongs to no project. */
  change?: SuggestedChange | null;
  createdAt: string;
  updatedAt: string;
}

export interface BacklogInput {
  title: string;
  lane: string;
  why: string;
  check: string;
  target: string | null;
  files: string[];
  size: string;
}

export interface BacklogReport {
  found: Record<string, number>;
  added: number;
  updated: number;
  reopened: number;
  blocked: number;
}

export interface Backlog {
  items: BacklogItem[];
  counts: Record<string, number>;
  report: BacklogReport | null;
}

export type CycleStatus = "running" | "kept" | "rejected" | "stopped" | "failed" | "applied" | "discarded";

/** One self-improvement cycle (`ratchet::Cycle`). */
export interface RatchetCycle {
  id: string;
  projectId: string;
  itemId: string | null;
  itemTitle: string;
  lane: string;
  status: CycleStatus;
  hypothesis: string;
  proposedBy: string;
  changes: Record<string, string>;
  settings: Record<string, string>;
  models: string[];
  result: string;
  /** The fitness tiers (`fitness::TierResult[]`), or null. */
  fitness: unknown;
  startedAt: string;
  finishedAt: string | null;
  seconds: number;
  goalId: string | null;
  branch: string | null;
  baseSha: string | null;
  files: string[];
  pruned: boolean;
  /** Your own project: the draft pull request a kept change opened. */
  prUrl?: string | null;
}

export interface RatchetLogEntry extends RatchetCycle {
  projectName: string;
}

/** One line of a cycle's log (`ratchet_log::Line`). */
export interface RatchetLogLine {
  at: string;
  /** When a step ended. */
  endedAt: string | null;
  kind: "stage" | "step" | "note";
  /** Steps only; `done` ended without a verdict. */
  state: "" | "running" | "ok" | "bad" | "done";
  text: string;
  detail: string;
  n: number | null;
  total: number | null;
}

export interface RatchetStatus {
  active: boolean;
  /** The run going on is this other project's: only one goes at a time. */
  elsewhere?: { id: string; name: string } | null;
  running: RatchetCycle | null;
  stopRequested: boolean;
  review: RatchetCycle[];
  counts: Record<string, number>;
  recent: RatchetCycle[];
  paused: string | null;
}

/** What a project's loop did lately (`ratchet::Digest`). */
export interface RatchetDigest {
  days: number;
  since: string;
  cycles: number;
  waiting: number;
  applied: number;
  discarded: number;
  rejected: number;
  failed: number;
  stopped: number;
  minutes: number;
  trend: string[];
  stuck: string[];
  merged: string[];
  line: string;
  /** Your own project: each command's latest reading ("Unit tests 44"). */
  numbers?: string[];
}

/** When a project's nights run (`ratchet::NightPlan`). */
export interface RatchetNightPlan {
  enabled: boolean;
  start: string;
  nights: number[];
  hours: number;
  acOnly: boolean;
  afterSleep: boolean;
}

export interface RatchetOverview {
  active: boolean;
  stopRequested: boolean;
  running: RatchetCycle | null;
  runningProject: string | null;
  review: { projectId: string; projectName: string; count: number }[];
  recent: number;
  recentKept: number;
  latestProject: string | null;
}

/** Something the coordinator did, or proposes. */
export interface DeskAction {
  kind: "start" | "queue" | "stop" | "remember";
  title: string;
  brief: string;
  threadId: string | null;
  status: "proposed" | "done" | "dismissed" | "failed";
  note: string | null;
}

/** A message in the project chat. */
export interface DeskMessage {
  id: string;
  projectId: string;
  role: "person" | "coordinator" | "event";
  text: string;
  actions: DeskAction[];
  threadId: string | null;
  createdAt: string;
}

export interface DeskTurn {
  messages: DeskMessage[];
  /** Threads were queued: start the next one if nothing is working. */
  queued: boolean;
  stop: string[];
}

/** A project's piece of work: a chat with a brief, a state and a report (threads.rs). */
export interface Thread {
  id: string;
  projectId: string;
  title: string;
  state: ThreadState;
  brief: string;
  report: string | null;
  /** Its own branch, when it works in a worktree. */
  branch: string | null;
  workspace: string | null;
  /** Files changed on its branch, while it waits for review. */
  changed: string[];
  queuePos: number | null;
  updatedAt: string;
}

/** A suggested first step: a title, and the message a chat starts with. */
export interface Starter {
  title: string;
  brief: string;
}

export interface Project extends ProjectDraft {
  id: string;
  /** First steps suggested for the goal, until started or dismissed. */
  starters: Starter[];
  /** Working style: the project chat and its dials (desk.rs). Missing on old fixtures. */
  style?: ProjectStyle;
  /** The project chat's model; the project model when null. */
  coordinatorModel?: string | null;
  createdAt: string;
  updatedAt: string;
}

/** One layer of a project chat's prompt on the context meter (budget.rs). */
export interface ContextLayer {
  key: string;
  label: string;
  /** Tokens it takes after trimming. */
  tokens: number;
  /** Tokens it would take in full. */
  full: number;
  /** Its share of the window; null for layers without one. */
  budget: number | null;
  trimmed: boolean;
  /** False when the number is an estimate. */
  measured: boolean;
}

export interface ContextReport {
  model: string | null;
  window: number;
  windowAuto: boolean;
  layers: ContextLayer[];
  reply: number;
  chatRoom: number;
  tight: boolean;
}

export interface UsageTotals {
  /** Known physical requests; absent in older exports. */
  modelRequests?: number;
  untrackedSteps?: number;
  steps: number;
  promptTokens: number;
  outputTokens: number;
  modelMs: number;
  wallMs: number;
}

export interface ProjectUsage {
  week: UsageTotals;
  all: UsageTotals;
}

/** One chat's or model's share of a project's model time (usage.rs). */
export interface UsageShare {
  key: string;
  label: string;
  threadState: ThreadState | null;
  totals: UsageTotals;
}

export interface UsageBreakdown {
  /** Slowest chats first, at most 10. */
  chats: UsageShare[];
  models: UsageShare[];
  /** The last 14 days, oldest first. */
  days: { date: string; modelMs: number; steps: number }[];
}

/** Something in a project's library (library.rs). */
/** A file in an assistant's own library (`shelf.rs`). */
export interface AssistantFile {
  name: string;
  by: "person" | "assistant";
  note: string;
  /** Read with every message, instead of looked up when needed. */
  always: boolean;
  kind: "text" | "pdf" | "image" | "other";
  size: number;
  /** Characters of text it can read; 0 when it can't read it. */
  chars: number;
  truncated: boolean;
  /** The first line of its text. */
  summary: string;
  addedAt: string;
}

export interface AssistantShelf {
  items: AssistantFile[];
  /** Characters the model has room for with every message. */
  room: number;
  /** Names of the "always" files that fit in it. */
  whole: string[];
}

export interface LibraryItem {
  kind: "file" | "made" | "image" | "source";
  name: string;
  /** Relative to the chat's folder for made files and images. */
  path: string | null;
  chatId: string | null;
  chatTitle: string | null;
  when: string | null;
  pinned: boolean;
  size: number;
  summary: string;
  edits: number;
}

export interface MemorySettings {
  /** What the person likes to be called; empty when unset. Older saves lack it. */
  name?: string;
  /** What every model should know about the person. */
  aboutYou: string;
  /** How they like answers. */
  style: string;
  useMemories: boolean;
  /** Offers the remember tool, so models can suggest memories. */
  suggest: boolean;
  /** Lets models look back at earlier chats. On unless turned off; older saves lack it. */
  pastChats?: boolean;
}

export interface Memory {
  id: string;
  text: string;
  /** The chat a model suggested it in; null when the person added it. */
  conversationId: string | null;
  createdAt: string;
  updatedAt: string;
  pinned?: boolean;
  /** Null or absent means Everywhere. */
  projectId?: string | null;
  lastUsedAt?: string | null;
  sourceKind?: "person" | "chat" | "dream" | string;
  sourceId?: string | null;
  sourceLabel?: string | null;
}

export interface ContextPart {
  kind: string;
  label: string;
  tokens: number;
  fullTokens?: number | null;
  hash: string;
  refKind?: string | null;
  refId?: string | null;
  text?: string | null;
  dropped?: boolean;
  reason?: string | null;
  children?: ContextPart[];
}

export interface ContextRecord {
  id: string;
  conversationId: string;
  messageId: string;
  window: number;
  used: number;
  truncated: boolean;
  compacted: boolean;
  parts: ContextPart[];
  createdAt: string;
}

export interface ContextChip {
  messageId: string;
  used: number;
  window: number;
  truncated: boolean;
}

export interface QuickAskSettings {
  enabled: boolean;
  /** An accelerator such as `Alt+Space`. */
  shortcut: string;
  /** `backend::model`; empty means the first model listed. */
  model: string;
  menuBar: boolean;
  /** The menu bar icon: Pip animated, Pip still, or the classic brackets. */
  menuIcon: MenuIcon;
}

export type MenuIcon = "pip" | "still" | "brackets";

export interface QuickAskView extends QuickAskSettings {
  /** The shortcut as a Mac user reads it, such as `⌥Space`. */
  shortcutLabel: string;
  /** Why the system refused the shortcut, when it did. */
  shortcutError: string | null;
  /** Offered shortcuts: accelerator and label. */
  shortcuts: [string, string][];
}

export interface QuickMessage {
  role: "user" | "assistant";
  content: string;
  /** The assistant that wrote a reply, by id. Null is Pip. */
  who?: string | null;
  /** The model that wrote it. */
  model?: string;
}

export type QuickEvent = { event: "delta"; data: { text: string } } | { event: "done" } | { event: "error"; data: { message: string } };

export type PullEvent =
  | { event: "started"; data: { jobId: string } }
  | { event: "progress"; data: { status: string; completed: number | null; total: number | null } }
  | { event: "finished"; data: { name: string } };

export interface ProbeSummary {
  id: string;
  title: string;
  category: string;
  categoryLabel: string;
  blurb: string;
  source: string;
}

export interface TraceMessage {
  role: string;
  content: string;
  tool_calls?: { function: { name: string; arguments: unknown } }[] | null;
  tool_name?: string | null;
}

export interface StepRequest {
  modelKey: string;
  model: string;
  messages: TraceMessage[];
  tools?: unknown[] | null;
  options: {
    numCtx: number;
    temperature?: number | null;
    topP?: number | null;
    topK?: number | null;
    seed?: number | null;
    numPredict?: number | null;
    think?: boolean | null;
    keepAlive?: string | null;
    maxTokens?: number | null;
  };
  knownTools?: string[];
}

export interface StepResponse {
  promptEvalCount?: number | null;
  promptEvalDuration?: number | null;
  loadDuration?: number | null;
  totalDuration?: number | null;
  evalCount?: number | null;
  evalDuration?: number | null;
  doneReason?: string | null;
  /** Dollars, when a cloud provider charged for it. */
  cost?: number | null;
  content: string;
  tokens?: TokenLens | null;
}

export interface ContextFill {
  system: number;
  tools: number;
  history: number;
  reply: number;
  numCtx: number;
  promptEvalCount?: number | null;
  truncated: boolean;
  compacted: boolean;
}

export interface FailureRecord {
  kind: string;
  label: string;
  raw: string;
  badAt?: number | null;
  expected: string;
  sentBack: string;
  recovered?: boolean | null;
  why: string;
  tool?: string | null;
}

export interface TraceStep {
  kind: string;
  title: string;
  body: string;
  atMs: number;
  durationMs: number | null;
  request?: StepRequest | null;
  response?: StepResponse | null;
  context?: ContextFill | null;
  failure?: FailureRecord | null;
  raw?: string | null;
  /** A subagent's own run, nested under the step that started it. */
  children?: TraceStep[];
  /** JPEG thumbnails (base64) of images a tool made in this step. */
  images?: string[];
}

export interface BranchLink {
  id: string;
  title: string;
  forkStep?: number | null;
}

export interface ForkFile {
  path: string;
  existed: boolean;
  original: string;
  proposed: string;
  deleted: boolean;
}

export interface FailureHit {
  traceId: string;
  title: string;
  model: string | null;
  stepIndex: number;
  kind: string;
  label: string;
  excerpt: string;
  createdAt: string;
}

/** One saved turn of a chat, without its steps. */
export interface TraceHead {
  id: string;
  title: string;
  model: string | null;
  createdAt: string;
}

export interface ForkEdits {
  systemPrompt?: string | null;
  messageIndex?: number | null;
  messageContent?: string | null;
  toolMessageIndex?: number | null;
  toolResult?: string | null;
  temperature?: number | null;
  topP?: number | null;
  clearTopP?: boolean;
  topK?: number | null;
  clearTopK?: boolean;
  seed?: number | null;
  clearSeed?: boolean;
  numPredict?: number | null;
  clearNumPredict?: boolean;
}

export interface TraceView {
  id: string;
  conversationId: string | null;
  source: string;
  title: string;
  model: string | null;
  createdAt: string;
  steps: TraceStep[];
  origin: string;
  replayable?: boolean;
  parentId?: string | null;
  parentTitle?: string | null;
  parentSteps?: TraceStep[];
  forkStep?: number | null;
  branches?: BranchLink[];
  forkFiles?: ForkFile[];
  forkWorkspace?: string | null;
  estimate?: CostEstimate | null;
}

export interface ProbeResult {
  id: string;
  probeId: string;
  title: string;
  category: string;
  model: string;
  score: number;
  passed: boolean;
  latencyMs: number;
  tokensPerSecond: number | null;
  output: string;
  detail: string;
  error: string | null;
  traceId: string | null;
  steps: TraceStep[];
}

export interface ProbeSession {
  id: string;
  title: string;
  models: string[];
  createdAt: string;
  results: ProbeResult[];
  estimate?: CostEstimate | null;
}

export interface ProveCategory {
  category: string;
  label: string;
  baseline: number[];
  adaptive: number[];
  meanBaseline: number;
  meanAdaptive: number;
  spreadBaseline: number | null;
  spreadAdaptive: number | null;
  withinNoise: boolean;
  noise: string;
  verdict: string;
}

export interface ProveModelReport {
  model: string;
  skipped: string | null;
  verdict: string;
  categories: ProveCategory[];
  loopingBaseline: number;
  loopingAdaptive: number;
  repairsBaseline: number;
  repairsAdaptive: number;
  secondsBaseline: number;
  secondsAdaptive: number;
  tokensBaseline: number;
  tokensAdaptive: number;
  handoffsBaseline: number;
  handoffsAdaptive: number;
}

export interface ProveReport {
  schema: number;
  suite: "quick" | "full";
  repeats: number;
  startedAt: string;
  finishedAt: string;
  cancelled: boolean;
  repro: Repro;
  models: ProveModelReport[];
  skipped: { model: string; reason: string }[];
  markdown: string;
}

export type ProveEvent =
  | { event: "started"; data: { total: number; models: string[]; suite: "quick" | "full"; repeats: number; out: string } }
  | { event: "progress"; data: { done: number; total: number; model: string; arm: "baseline" | "adaptive"; task: string; repetition: number } }
  | { event: "modelFinished"; data: { report: ProveModelReport } }
  | { event: "finished"; data: { report: ProveReport } };

/** Facts stored with a result so it can be run again. Missing facts are the word "unknown". */
export interface Repro {
  digest: string;
  quantization: string;
  harnessVariant: string;
  harnessOptions: unknown;
  packName: string;
  packVersion: string;
  probeName: string;
  ollamaVersion: string;
  chip: string;
  memoryBytes: number | null;
  memoryLabel: string;
  osVersion: string;
}

export type CardKind = "probe" | "bakeoff" | "lab" | "prove";

export interface CardDial {
  name: string;
  value: string;
}

export interface ChartBar {
  label: string;
  model: string;
  value: number;
}

export interface CardModel {
  model: string;
  digest: string;
  quantization: string;
}

export interface ScorePoint {
  probeId: string;
  label: string;
  model: string;
  score: number;
  passed: boolean;
}

export type RerunRecipe =
  | { kind: "probes"; probeIds: string[]; models: string[] }
  | { kind: "bakeoff"; prompt: string; models: string[]; useTools: boolean; workspace: string; profileId: string | null }
  | { kind: "lab"; model: string; probeIds: string[]; variantA: unknown; variantB: unknown; repetitions: number }
  | { kind: "prove"; models: string[]; suite: string; repetitions: number };

export type FingerprintConfidence = "none" | "low" | "solid";

export interface FingerprintSource {
  probeId: string;
  title: string;
  sessionId: string;
  score: number;
  createdAt: string;
}

export interface AxisScore {
  id: string;
  label: string;
  /** 0 to 1. Null when this machine has not measured the axis. */
  value: number | null;
  confidence: FingerprintConfidence;
  samples: number;
  latest: string | null;
  note: string;
  sources: FingerprintSource[];
}

export interface Fingerprint {
  model: string;
  axes: AxisScore[];
}

export interface FingerprintPlan {
  fingerprint: Fingerprint;
  missingProbeIds: string[];
  lowProbeIds: string[];
}

export type LineageRelation = "finetune" | "quantized" | "merge" | "adapter";

export interface LineageLink {
  childId: string;
  parentId: string;
  relation: LineageRelation;
  citation: string;
  inferred: boolean;
}

export interface LineageNode {
  id: string;
  label: string;
  installed: boolean;
  downloads: number | null;
  family: string | null;
}

export interface LineageGraph {
  focus: string | null;
  nodes: LineageNode[];
  links: LineageLink[];
  offline: boolean;
  note: string;
}

export interface ExperimentCard {
  schema: number;
  id: string;
  kind: CardKind;
  title: string;
  question: string;
  createdAt: string;
  dials: CardDial[];
  verdict: string;
  chart: ChartBar[];
  repro: Repro;
  models: CardModel[];
  points: ScorePoint[];
  rerun: RerunRecipe;
  note: string;
  /** Present when the card's runs measured at least one fingerprint axis. */
  fingerprints?: Fingerprint[] | null;
  /** Energy and hosted-price estimate copied from the run that made the card. */
  estimate?: CostEstimate | null;
}

export interface CardSummary {
  id: string;
  kind: CardKind;
  title: string;
  question: string;
  verdict: string;
  createdAt: string;
}

export interface ComparisonRow {
  label: string;
  model: string;
  cardPassed: boolean;
  localPassed: boolean;
  cardScore: number;
  localScore: number;
  relation: "similar" | "different" | string;
}

export interface Comparison {
  rows: ComparisonRow[];
  summary: string;
  note: string;
}

export interface RerunReport {
  card: ExperimentCard;
  fresh: ScorePoint[];
  comparison: Comparison;
}

export interface PackCategory {
  id: string;
  teaches: string;
}

export interface PackProbeNote {
  id: string;
  teaches: string;
}

export interface PackInfo {
  id: string;
  name: string;
  version: string;
  author: string;
  source: string;
  path: string | null;
  gitUrl: string | null;
  enabled: boolean;
  probeCount: number;
  categories: PackCategory[];
  probes: PackProbeNote[];
  builtin: boolean;
}

export interface BoardRow {
  model: string;
  quant: string;
  tokensPerSecond: number | null;
  ttftMs: number | null;
  memoryBytes: number | null;
  probeScore: number;
  runs: number;
  lastRun: string;
  fits: boolean;
  energyWh: number | null;
  whPerPassed: number | null;
  whLabel: string;
  energyBasis: string;
  energySource: string;
}

export interface Intuition {
  correct: number;
  total: number;
  score: number | null;
}

export interface GradedGuess {
  probeId: string;
  model: string;
  correct: boolean;
}

export interface TokenGuessReport {
  hit: boolean;
  intuition: Intuition;
}

export interface RecallCell {
  size: number;
  depth: number;
  recalled: boolean;
  output: string;
  error?: string | null;
}

export interface RecallRun {
  id: string;
  model: string;
  fact: string;
  createdAt: string;
  cancelled: boolean;
  cells: RecallCell[];
}

export type RecallEvent =
  | { event: "started"; data: { total: number; fact: string; model: string } }
  | { event: "progress"; data: { index: number; total: number; size: number; depth: number } }
  | { event: "cell"; data: { cell: RecallCell } }
  | { event: "finished"; data: { run: RecallRun } };

export type ProbeEvent =
  | { event: "started"; data: { sessionId: string; total: number; jobId: string } }
  | { event: "probeStarted"; data: { probeId: string; model: string; index: number; total: number } }
  | { event: "probeFinished"; data: { result: ProbeResult } }
  | { event: "skipped"; data: { skipped: SkippedProbe } }
  | { event: "finished"; data: { session: ProbeSession } };

/** A vision probe that did not run because the model can't read images. */
export interface SkippedProbe {
  probeId: string;
  title: string;
  model: string;
  reason: string;
}

export type LabDial =
  | "systemPrompt"
  | "toolMode"
  | "schemaVerbosity"
  | "temperature"
  | "topP"
  | "topK"
  | "seed"
  | "numPredict"
  | "numCtx"
  | "think"
  | "planFirst"
  | "delegate"
  | "skill";

export interface LabVariant {
  systemPrompt: string;
  toolMode: "native" | "prompt";
  schemaVerbosity: "full" | "minimal";
  temperature: number;
  topP: number | null;
  topK: number | null;
  seed: number | null;
  numPredict: number | null;
  numCtx: number;
  think: boolean | null;
  /** Ask for a plan, approve it as written, then run the probe. Missing means off. */
  planFirst?: boolean;
  /** Hand the probe to a subagent that sees only the main model's brief. Missing means off. */
  delegate?: boolean;
  /** A library skill added to the system prompt. Empty or missing means none. */
  skill?: string;
  /** The skill's text when the experiment ran. Filled in by the app. */
  skillText?: string;
}

export interface LabSpec {
  id?: string | null;
  model: string;
  variantA: LabVariant;
  variantB: LabVariant;
  allowConfounded?: boolean;
  repetitions?: number;
  probeIds: string[];
  title?: string | null;
}

export interface LabCloneEdits {
  variantA?: LabVariant | null;
  variantB?: LabVariant | null;
  allowConfounded?: boolean | null;
  repetitions?: number | null;
  probeIds?: string[] | null;
  title?: string | null;
}

export interface LabTrial {
  id: string;
  variant: string;
  probeId: string;
  title: string;
  category: string;
  repetition: number;
  passed: boolean;
  score: number;
  repairRate: number | null;
  tokensPerSecond: number | null;
  latencyMs: number;
  promptTokens: number | null;
  steps: number;
  traceId: string | null;
  request?: StepRequest | null;
}

export interface LabExperiment {
  id: string;
  title: string;
  model: string;
  modelDigest: string | null;
  dial: LabDial | null;
  differing: LabDial[];
  confounded: boolean;
  repetitions: number;
  variantA: LabVariant;
  variantB: LabVariant;
  probeIds: string[];
  createdAt: string;
  updatedAt: string;
  trials: LabTrial[];
  estimate?: CostEstimate | null;
}

export interface LabExperimentSummary {
  id: string;
  title: string;
  model: string;
  modelDigest: string | null;
  dial: LabDial | null;
  confounded: boolean;
  repetitions: number;
  createdAt: string;
  updatedAt: string;
  trialCount: number;
}

export type LabEvent =
  | { event: "started"; data: { experimentId: string; total: number; jobId: string } }
  | { event: "trialFinished"; data: { trial: LabTrial } }
  | { event: "finished"; data: { experiment: LabExperiment } };

export interface RunSummary {
  id: string;
  kind: string;
  title: string;
  subtitle: string;
  createdAt: string;
}

/** The versions of one chat turn, after an edit or retry (branches.rs). */
export interface TurnVersions {
  /** The message before the turn, or "" for the chat's first turn. */
  anchorId: string;
  /** The user message that starts the visible version. */
  turnId: string;
  /** 1-based position of the visible version, oldest first. */
  current: number;
  total: number;
  /** Stored version to show for ‹, if any. */
  prev: string | null;
  /** Stored version to show for ›, if any. */
  next: string | null;
}

export interface TurnEdit {
  messageId: string;
  files: string[];
  reverted: boolean;
}

export interface LessonPreset {
  dial?: string | null;
  temperatureA?: number | null;
  temperatureB?: number | null;
  repetitions?: number | null;
  showEnergy?: boolean | null;
}

export type LessonFeature = "lab" | "tokens" | "compare" | "board" | "recall" | "runs" | "fingerprint";

export interface LessonTry {
  feature: LessonFeature;
  label: string;
  preset?: LessonPreset | null;
}

export interface LessonChoice {
  id: string;
  text: string;
}

export interface LessonCheck {
  prompt: string;
  choices: LessonChoice[];
  answer: string;
  explain: string;
}

export interface LessonStep {
  id: string;
  title: string;
  body: string;
  tryIt?: LessonTry | null;
  check?: LessonCheck | null;
}

export interface Lesson {
  id: string;
  title: string;
  summary: string;
  minutes: number;
  steps: LessonStep[];
}

export interface LessonPack {
  schema: number;
  id: string;
  name: string;
  version: string;
  lessons: Lesson[];
}

export interface LessonProgress {
  schema: number;
  step: number;
  completed: boolean;
  answers: Record<string, string>;
}

export interface LessonProgressRow {
  lessonId: string;
  progress: LessonProgress;
}

export interface LessonCatalog {
  pack: LessonPack;
  progress: LessonProgressRow[];
}

export interface RevertReport {
  restored: string[];
  removed: string[];
  skipped: string[];
  /** Files changed after the turn. When there are any, nothing was restored. */
  changed: string[];
  summary: string;
}

export type ImageBackend = "off" | "builtin" | "openai" | "drawthings" | "comfyui";

export interface ImageGenSettings {
  provider: ImageBackend;
  url: string;
  /** Model name, for the OpenAI-compatible backend (such as Ollama's x/z-image-turbo). */
  model: string;
  apiKey: string;
  width: number;
  height: number;
  /** Draw Things sampler steps; 0 uses the app's own setting. */
  steps: number;
  /** ComfyUI workflow in API format, for generating. */
  workflow: string;
  /** ComfyUI workflow in API format, for editing. Empty means no image_edit. */
  editWorkflow: string;
  /** Have a vision model check each image and say whether to try again. */
  review: boolean;
  /** Model key that checks images. Empty uses the chat's own model. */
  reviewModel: string;
  /** Redos the agent may make in one turn after a REDO verdict. */
  reviewRetries: number;
  /** Catalog id of the built-in engine's model. */
  engineModel: string;
  /** Minutes the built-in engine stays loaded with no work; 0 keeps it. */
  idleMinutes: number;
  /** Model for /v1/images/edits on the OpenAI-compatible backend. Empty means no image_edit there. */
  editModel: string;
}

/** A model the built-in image engine can download (src-tauri/imagemodels/catalog.json). */
export interface EngineModel {
  id: string;
  name: string;
  quant: string;
  repo: string;
  family: string;
  create: boolean;
  edit: boolean;
  downloadGb: number;
  minRamGb: number;
  license: string;
  commercial: boolean;
  licenseUrl?: string | null;
  steps: number;
  blurb: string;
  installed: boolean;
  /** Bytes from an unfinished download. */
  partialBytes: number;
  /** Free disk needed to set it up, engine included when it isn't installed yet. */
  needBytes: number;
  recommended: boolean;
}

export interface ImageEngineStatus {
  /** Why this Mac can't run the engine; null when it can. */
  unsupported: string | null;
  installed: boolean;
  ramBytes: number | null;
  freeBytes: number | null;
  sideCap: number;
  models: EngineModel[];
  process: { running: boolean; busy: boolean; loaded: string | null; lastError: string | null };
  root: string;
  logPath: string;
}

export type SetupEvent =
  | { event: "step"; data: { label: string; done: number | null; total: number | null; bytesPerSec: number | null } }
  | { event: "finished"; data?: undefined };

export interface EngineTestResult {
  /** Base64 PNG. */
  image: string;
  text: string;
}

export type WebSearchProvider = "off" | "searxng" | "brave" | "tavily";

export interface WebSearchSettings {
  provider: WebSearchProvider;
  /** The SearXNG instance, such as http://localhost:8080. */
  url: string;
  /** Typed key; saved Tavily credentials stay in the backend secret store. */
  apiKey: string;
  tavilyKeyAvailable?: boolean;
  /** Results the model gets when it doesn't ask for a number. */
  results: number;
}

export interface SearchResult {
  title: string;
  url: string;
  snippet: string;
}

export const api = {
  listModels: () => invoke<ModelList>("list_models"),
  getRuntimeSettings: () => invoke<RuntimeSettings>("get_runtime_settings"),
  setRuntimeSettings: (
    vramBudget: string,
    keepAlive: string,
    embeddingModel: string,
    shellSandbox: boolean,
    tokenLens: boolean,
  ) =>
    invoke<RuntimeSettings>("set_runtime_settings", {
      vramBudget,
      keepAlive,
      embeddingModel,
      shellSandbox,
      tokenLens,
    }),
  getUiLab: () => invoke<boolean>("get_ui_lab"),
  setUiLab: (enabled: boolean) => invoke<boolean>("set_ui_lab", { enabled }),
  setShellSandbox: (enabled: boolean) =>
    invoke<RuntimeSettings>("set_shell_sandbox", { enabled }),
  setCostSettings: (watts: string, usdPerKwh: string, pricesJson: string) =>
    invoke<RuntimeSettings>("set_cost_settings", { watts, usdPerKwh, pricesJson }),
  refreshPowerReading: () => invoke<RuntimeSettings>("refresh_power_reading"),
  listLessons: () => invoke<LessonCatalog>("list_lessons"),
  saveLessonProgress: (
    lessonId: string,
    step: number,
    completed: boolean,
    answers: Record<string, string>,
  ) => invoke<LessonProgress>("save_lesson_progress", { lessonId, step, completed, answers }),
  listEmbeddingModels: () => invoke<string[]>("list_embedding_models"),
  indexStatus: (workspace: string) => invoke<IndexStatus>("index_status", { workspace }),
  indexWorkspace: (workspace: string) => invoke<IndexStatus>("index_workspace", { workspace }),
  setActiveWorkspace: (workspace: string | null) =>
    invoke<void>("set_active_workspace", { workspace }),
  listBackends: () => invoke<BackendConfig[]>("list_backends"),
  saveBackends: (backends: BackendConfig[]) => invoke<void>("save_backends", { backends }),
  testBackend: (backend: BackendConfig) => invoke<ModelList>("test_backend", { backend }),
  listProfiles: () => invoke<Profile[]>("list_profiles"),
  saveProfile: (profile: Profile) => invoke<Profile>("save_profile", { profile }),
  /** Deletes an assistant and its library. Its chats stay. */
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  assistantPlan: (profileId: string) => invoke<AssistantPlan>("assistant_plan", { profileId }),
  saveAssistantJob: (job: AssistantJob) => invoke<AssistantJob>("save_assistant_job", { job }),
  deleteAssistantJob: (id: string) => invoke<void>("delete_assistant_job", { id }),
  /** Answers when the run is over. A trial moves nothing. */
  runAssistantJob: (id: string, trial: boolean) => invoke<AssistantRun>("run_assistant_job", { id, trial }),
  stopAssistantRun: () => invoke<void>("stop_assistant_run"),
  /** Puts back all a run cleared, or one email of it. */
  undoAssistantRun: (id: string, threadId: string | null) => invoke<AssistantRun>("undo_assistant_run", { id, threadId }),
  mailMove: (id: string) => invoke<MailMove | null>("mail_move", { id }),
  /** Brings emails a chat archived back to the inbox. */
  undoMailMove: (id: string) => invoke<MailMove>("undo_mail_move", { id }),
  assistantLibrary: (id: string, model: string | null) => invoke<AssistantShelf>("assistant_library", { id, model }),
  /** `data` is base64 or a data URL. */
  addAssistantFile: (id: string, name: string, data: string) =>
    invoke<{ item: AssistantFile; replaced: boolean }>("add_assistant_file", { id, name, data }),
  setAssistantFile: (id: string, name: string, note: string, always: boolean) =>
    invoke<void>("set_assistant_file", { id, name, note, always }),
  removeAssistantFile: (id: string, name: string) => invoke<void>("remove_assistant_file", { id, name }),
  readAssistantFile: (id: string, name: string) => invoke<string>("read_assistant_file", { id, name }),
  /** Shows a file in Finder, or the folder without a name. */
  showAssistantFiles: (id: string, name: string | null) => invoke<void>("show_assistant_files", { id, name }),
  setConversationProfile: (id: string, profileId: string | null) =>
    invoke<void>("set_conversation_profile", { id, profileId }),
  modelVision: (model: string) => invoke<Vision>("model_vision", { model }),
  setVisionMode: (model: string, mode: VisionMode) => invoke<void>("set_vision_mode", { model, mode }),
  getToolMode: (model: string) => invoke<ToolMode>("get_tool_mode", { model }),
  getModelTuning: (model: string) => invoke<ModelTuning>("get_model_tuning", { model }),
  /** `value` null gives the setting back to tuning. */
  setModelTuningDial: (model: string, dial: TuningDialId, value: string | null) =>
    invoke<ModelTuning>("set_model_tuning_dial", { model, dial, value }),
  setModelTuningEnabled: (model: string, enabled: boolean) =>
    invoke<ModelTuning>("set_model_tuning_enabled", { model, enabled }),
  /** Settings that repeated failures or Lab results point to, waiting for an answer. */
  getTuningSuggestions: (model: string) => invoke<BacklogItem[]>("get_tuning_suggestions", { model }),
  /** Accepting changes the setting. Dismissing puts the suggestion away. */
  answerTuningSuggestion: (id: string, accept: boolean) => invoke<void>("answer_tuning_suggestion", { id, accept }),
  setToolMode: (model: string, mode: ToolMode) => invoke<void>("set_tool_mode", { model, mode }),
  getModelPrefs: (model: string) => invoke<ModelPrefs>("get_model_prefs", { model }),
  setModelPref: (
    model: string,
    pref: "numCtx" | "temperature" | "think" | "topP" | "topK" | "seed" | "numPredict",
    value: string | null,
  ) => invoke<ModelPrefs>("set_model_pref", { model, pref, value }),
  modelTests: () => invoke<ModelTests>("model_tests"),
  modelTestState: () => invoke<ModelTestState>("model_test_state"),
  /** Tests one model on one job kit; how it goes comes as `model-test`. */
  startModelTest: (model: string, kit: string, repeats: number) => invoke<void>("start_model_test", { model, kit, repeats }),
  stopModelTest: () => invoke<void>("stop_model_test"),
  dismissModelTest: () => invoke<void>("dismiss_model_test"),
  listConversations: () => invoke<Conversation[]>("list_conversations"),
  createConversation: (model: string | null, workspace: string | null) =>
    invoke<Conversation>("create_conversation", { model, workspace }),
  listenStatus: () => invoke<Listening | null>("listen_status"),
  listenSources: () => invoke<ListenSources>("listen_sources"),
  /** Starts writing down a call, and returns the chat it's written into. */
  listenStart: (how: ListenStart) => invoke<Conversation>("listen_start", { ...how }),
  listenStop: () => invoke<void>("listen_stop"),
  /** Opens the page of System Settings that lets Outrein hear this side. */
  listenAllow: (who: Speaker) => invoke<void>("listen_allow", { who }),
  /** Loads a model ahead of the first question. Does nothing for a cloud model. */
  wakeModel: (model: string) => invoke<void>("wake_model", { model }),
  talkVoiceStatus: (mainBytes?: number, choice?: string) => invoke<TalkVoiceStatus>("talk_voice_status", { mainBytes: mainBytes ?? 0, choice: choice ?? "auto" }),
  talkVoiceGet: (choice?: string) => invoke<void>("talk_voice_get", { choice: choice ?? "auto" }),
  talkVoiceOpen: (choice?: string) => invoke<void>("talk_voice_open", { choice: choice ?? "auto" }),
  talkVoiceClose: () => invoke<void>("talk_voice_close"),
  talkVoiceRoute: (text: string) => invoke<string>("talk_voice_route", { text }),
  talkVoiceReply: (conversationId: string | null, text: string, kind: "chat" | "ack" | "summary", onEvent: (e: { text: string }) => void) => {
    const channel = new Channel<{ text: string }>();
    channel.onmessage = onEvent;
    return invoke<string>("talk_voice_reply", { conversationId, text, kind, onEvent: channel });
  },
  /** Reads text aloud; how it goes comes as `speak-state`. */
  speakStart: (id: string, text: string, voice: string | null, rate: number) => invoke<void>("speak_start", { id, text, voice, rate }),
  speakStop: () => invoke<void>("speak_stop"),
  /** The voices on this Mac, the best first. */
  speakVoices: () => invoke<Voice[]>("speak_voices"),
  /** Makes the sound of what comes next, so it follows without a gap. */
  speakPrepare: (text: string, voice: string | null, rate: number) => invoke<void>("speak_prepare", { text, voice, rate }),
  speakWarm: (voice: string | null, rate: number) => invoke<void>("speak_warm", { voice, rate }),
  speakNatural: () => invoke<NaturalVoice>("speak_natural"),
  /** Downloads it; how it goes comes as `speak-natural`. */
  speakNaturalGet: () => invoke<void>("speak_natural_get"),
  speakNaturalStop: () => invoke<void>("speak_natural_stop"),
  speakNaturalRetry: () => invoke<void>("speak_natural_retry"),
  speakNaturalRemove: () => invoke<void>("speak_natural_remove"),
  /** `handsFree` ends it at a pause, for a conversation. `barge` keeps listening while Pip speaks. */
  dictateStart: (handsFree?: boolean, barge?: boolean) => invoke<Dictation>("dictate_start", { handsFree, barge }),
  /** Whether this Mac can cancel the echo of Pip's voice. */
  dictateBargeReady: () => invoke<boolean>("dictate_barge_ready"),
  /** Pip is still in his speaking turn, including the gap between sentences. */
  dictatePipTalking: (on: boolean) => invoke<void>("dictate_pip_talking", { on }),
  /** How readily Talk treats room sound as a cut-in. */
  dictateCutInSensitivity: (level: string) => invoke<void>("dictate_cut_in_sensitivity", { level }),
  /** Closes the microphone and has the words written. */
  dictateDone: () => invoke<void>("dictate_done"),
  /** Closes the microphone and throws away what was said. */
  dictateCancel: () => invoke<void>("dictate_cancel"),
  /** Keeps the spoken part of a reply that was cut in. */
  talkKeepSpoken: (conversationId: string, messageId: string, content: string) =>
    invoke<Message>("talk_keep_spoken", { conversationId, messageId, content }),
  talkTiming: (conversationId?: string | null) => invoke<TalkTiming | null>("talk_timing", { conversationId: conversationId ?? null }),
  talkTimingRoute: (route: string) => invoke<void>("talk_timing_route", { route }),
  /** Why this computer can't take dictation, if it can't. */
  dictateProblem: () => invoke<string | null>("dictate_problem"),
  /** Gets the speech model alone; how it goes comes as `listen-models`. */
  dictateGetModel: () => invoke<void>("dictate_get_model"),
  listenModels: () => invoke<ListenModels>("listen_models"),
  /** Gets the ones that are missing; how it goes comes as `listen-models`. */
  listenGetModels: () => invoke<void>("listen_get_models"),
  listenStopModels: () => invoke<void>("listen_stop_models"),
  listenNameSpeaker: (conversation: string, speaker: number, name: string) => invoke<void>("listen_name_speaker", { conversation, speaker, name }),
  getMeeting: (conversation: string) => invoke<Meeting | null>("get_meeting", { conversation }),
  /** Every call that was written down, newest first. */
  listMeetings: () => invoke<MeetingRow[]>("list_meetings"),
  /** The calls where these words were said, best first. */
  searchMeetings: (query: string) => invoke<MeetingFound[]>("search_meetings", { query }),
  getMeetingNotes: (conversation: string) => invoke<MeetingNotes | null>("get_meeting_notes", { conversation }),
  /** Puts a call in line for its notes. `anywhere` is a yes to a model that isn't on this Mac. */
  writeMeetingNotes: (conversation: string, model: string | null, anywhere = false) =>
    invoke<void>("write_meeting_notes", { conversation, model, anywhere }),
  saveMeetingNotes: (conversation: string, items: MeetingItem[]) => invoke<void>("save_meeting_notes", { conversation, items }),
  /** What the person still has to do, from every call. */
  listFollowUps: () => invoke<FollowUp[]>("list_follow_ups"),
  tickFollowUp: (conversation: string, item: number, done: boolean) => invoke<void>("tick_follow_up", { conversation, item, done }),
  createComparison: (models: string[], workspace: string | null, profileId: string | null) =>
    invoke<Conversation[]>("create_comparison", { models, workspace, profileId }),
  setWorkspace: (id: string, workspace: string | null) =>
    invoke<void>("set_workspace", { id, workspace }),
  scratchInfo: (id: string) => invoke<ScratchInfo>("scratch_info", { id }),
  /** The chat's other folders, then the always-allowed ones. Without an id, only those. */
  listFolders: (id: string | null) => invoke<FolderView[]>("list_folders", { id }),
  /** Allows a folder for the chat, or for every chat without an id. */
  allowFolder: (id: string | null, path: string) => invoke<FolderView[]>("allow_folder", { id, path }),
  removeFolder: (id: string | null, path: string) => invoke<FolderView[]>("remove_folder", { id, path }),
  /** Makes an allowed folder the chat's own folder, creating it if needed. */
  useFolderForChat: (id: string, path: string) => invoke<void>("use_folder_for_chat", { id, path }),
  promoteScratch: (id: string, dest: string) => invoke<ScratchPromoted>("promote_scratch", { id, dest }),
  /** Copies a file of the chat (relative to its folder, or absolute inside it) to `dest`. */
  saveChatFile: (id: string, path: string, dest: string) => invoke<void>("save_chat_file", { id, path, dest }),
  /** Opens a file of the chat with its default app, or shows it in Finder. */
  openChatFile: (id: string, path: string, reveal: boolean) => invoke<void>("open_chat_file", { id, path, reveal }),
  /** A text file from the chat's folder, for the artifacts panel (2 MB at most). */
  readChatFile: (id: string, path: string) => invoke<string>("read_chat_file", { id, path }),
  /** One of the chat's images as a data URL, for the files pane. */
  readChatImage: (id: string, path: string) => invoke<string>("read_chat_image", { id, path }),
  getStepLimit: () => invoke<StepLimitSettings>("get_step_limit"),
  getHandoffSettings: () => invoke<HandoffSettings>("get_handoff_settings"),
  setHandoffSettings: (settings: HandoffSettings) => invoke<HandoffSettings>("set_handoff_settings", { settings }),
  cloudStatus: () => invoke<CloudStatus[]>("hosted_status"),
  /** Signs in with the browser, or takes a key. False when the person stopped it. */
  cloudConnect: (providerId: string, key?: string) => invoke<boolean>("hosted_connect", { providerId, key }),
  cloudCancel: () => invoke<void>("hosted_cancel"),
  cloudCatalog: (providerId: string) => invoke<CloudModel[]>("hosted_catalog", { providerId }),
  cloudChange: (settings: CloudSettings) => invoke<void>("hosted_change", { settings }),
  cloudDisconnect: (providerId: string) => invoke<void>("hosted_disconnect", { providerId }),
  declineHandoff: (id: string) => invoke<void>("decline_handoff", { id }),
  setStepLimit: (settings: StepLimitSettings) => invoke<StepLimitSettings>("set_step_limit", { settings }),
  getScratchSettings: () => invoke<ScratchSettings>("get_scratch_settings"),
  setScratchSettings: (settings: ScratchSettings) => invoke<ScratchSettings>("set_scratch_settings", { settings }),
  listTurnEdits: (conversationId: string) =>
    invoke<TurnEdit[]>("list_turn_edits", { conversationId }),
  /** Without `overwrite`, stops and names the files that have changed since the turn. */
  revertTurn: (conversationId: string, messageId: string, overwrite: boolean) =>
    invoke<RevertReport>("revert_turn", { conversationId, messageId, overwrite }),
  respondToolCall: (callId: string, decision: Decision) =>
    invoke<void>("respond_tool_call", { callId, decision }),
  setConversationReview: (id: string, mode: boolean | null) =>
    invoke<void>("set_conversation_review", { id, mode }),
  setConversationPlan: (id: string, mode: boolean | null) =>
    invoke<void>("set_conversation_plan", { id, mode }),
  respondPlan: (planId: string, decision: PlanDecision) =>
    invoke<boolean>("respond_plan", { planId, decision }),
  pendingChangeset: (conversationId: string) =>
    invoke<ChangesetView | null>("pending_changeset", { conversationId }),
  respondChangeset: (changesetId: string, decision: ChangesetDecision) =>
    invoke<ChangesetView | null>("respond_changeset", { changesetId, decision }),
  revertChangeset: (id: string) => invoke<string>("revert_changeset", { id }),
  listBakeoffs: () => invoke<BakeoffDetail[]>("list_bakeoffs"),
  getBakeoff: (id: string) => invoke<BakeoffDetail>("get_bakeoff", { id }),
  stageBakeoffWinner: (runId: string) =>
    invoke<ChangesetView>("stage_bakeoff_winner", { runId }),
  /** Null when someone stopped it: then nothing was saved. */
  startBakeoff: (
    prompt: string,
    workspace: string,
    profileId: string | null,
    models: string[],
    useTools: boolean,
    onEvent: (e: BakeoffEvent) => void,
  ) => {
    const channel = new Channel<BakeoffEvent>();
    channel.onmessage = onEvent;
    return invoke<BakeoffDetail | null>("start_bakeoff", {
      prompt,
      workspace,
      profileId,
      models,
      useTools,
      onEvent: channel,
    });
  },
  listToolSettings: () => invoke<ToolSetting[]>("list_tool_settings"),
  setToolPermission: (name: string, permission: Permission) =>
    invoke<void>("set_tool_permission", { name, permission }),
  listCommandRules: () => invoke<CommandRule[]>("list_command_rules"),
  addCommandRule: (pattern: string, action: Permission) =>
    invoke<CommandRule>("add_command_rule", { pattern, action }),
  removeCommandRule: (id: string) => invoke<void>("remove_command_rule", { id }),
  getHookSettings: () => invoke<HookSettings>("get_hook_settings"),
  saveHook: (hook: HookDraft) => invoke<Hook>("save_hook", { hook }),
  removeHook: (id: string) => invoke<void>("remove_hook", { id }),
  setHooksEnabled: (enabled: boolean) => invoke<void>("set_hooks_enabled", { enabled }),
  getNextStepSettings: () => invoke<NextStepSettings>("get_next_step_settings"),
  saveNextStepSettings: (settings: NextStepSettings) =>
    invoke<NextStepSettings>("save_next_step_settings", { settings }),
  getSubagentSettings: () => invoke<SubagentSettings>("get_subagent_settings"),
  saveSubagents: (agents: SubagentDef[]) => invoke<SubagentDef[]>("save_subagents", { agents }),
  setSubagentsEnabled: (enabled: boolean) => invoke<void>("set_subagents_enabled", { enabled }),
  getTransformEnabled: () => invoke<boolean>("get_transform_enabled"),
  setTransformEnabled: (enabled: boolean) => invoke<void>("set_transform_enabled", { enabled }),
  getImageGen: () => invoke<ImageGenSettings>("get_image_gen"),
  checkImageGen: (settings: ImageGenSettings) => invoke<string>("check_image_gen", { settings }),
  setImageGen: (settings: ImageGenSettings) => invoke<ImageGenSettings>("set_image_gen", { settings }),
  imageEngineStatus: () => invoke<ImageEngineStatus>("image_engine_status"),
  installImageModel: (modelId: string, makeDefault: boolean, onEvent: (e: SetupEvent) => void) => {
    const channel = new Channel<SetupEvent>();
    channel.onmessage = onEvent;
    return invoke<ImageGenSettings>("install_image_model", { modelId, makeDefault, onEvent: channel });
  },
  cancelImageSetup: () => invoke<void>("cancel_image_setup"),
  deleteImageModel: (modelId: string) => invoke<ImageGenSettings>("delete_image_model", { modelId }),
  stopImageEngine: () => invoke<void>("stop_image_engine"),
  removeImageEngine: () => invoke<ImageGenSettings>("remove_image_engine"),
  testImageEngine: (onEvent: (e: SetupEvent) => void) => {
    const channel = new Channel<SetupEvent>();
    channel.onmessage = onEvent;
    return invoke<EngineTestResult>("test_image_engine", { onEvent: channel });
  },
  getChronicleNews: () => invoke<NewsSettings>("get_chronicle_news"),
  setChronicleNews: (settings: NewsSettings) => invoke<NewsSettings>("set_chronicle_news", { settings }),
  chronicleNews: (refresh = false) => invoke<NewsFeed>("chronicle_news", { refresh }),
  getWebSearch: () => invoke<WebSearchSettings>("get_web_search"),
  setWebSearch: (settings: WebSearchSettings) => invoke<WebSearchSettings>("set_web_search", { settings }),
  testWebSearch: (settings: WebSearchSettings, query: string) =>
    invoke<SearchResult[]>("test_web_search", { settings, query }),
  getSkillSettings: (workspace: string | null) => invoke<SkillSettings>("get_skill_settings", { workspace }),
  setSkillsEnabled: (enabled: boolean) => invoke<void>("set_skills_enabled", { enabled }),
  setSkillEnabled: (name: string, enabled: boolean) => invoke<void>("set_skill_enabled", { name, enabled }),
  createSkill: (name: string, description: string, body: string) =>
    invoke<Skill>("create_skill", { name, description, body }),
  listLibrarySkills: () => invoke<string[]>("list_library_skills"),
  sleepStatus: () => invoke<SleepStatus>("sleep_status"),
  goToSleep: (options: StartSleep) => invoke<void>("go_to_sleep", { options }),
  wakeUp: () => invoke<boolean>("wake_up"),
  sleepNights: (archive = false) => invoke<NightSummary[]>("sleep_nights", { archive }),
  sleepNight: (id: string) => invoke<NightDetail>("sleep_night", { id }),
  synthesisIdeas: () => invoke<SynthesisIdea[]>("synthesis_ideas"),
  reviewSynthesis: (id: string, status: SynthesisIdea['status']) => invoke<void>("review_synthesis", { id, status }),
  knowledgeBrowse: () => invoke<KnowledgeData>("knowledge_browse"),
  knowledgeConnections: (id: string) => invoke<KnowledgeConnection[]>("knowledge_connections", { id }),
  knowledgeContext: (project: string | null, window: number) => invoke<KnowledgeContextLayer[]>("knowledge_context", { project, window }),
  sleepNightMap: (id: string) => invoke<DreamMap>("sleep_night_map", { id }),
  sleepPendingCount: () => invoke<number>("sleep_pending_count"),
  sleepDecide: (id: string, action: SleepDecision, text?: string) =>
    invoke<string>("sleep_decide", { id, action, text: text ?? null }),
  sleepUndo: (night: string, project?: string) =>
    invoke<{ restored: string[]; skipped: string[] }>("sleep_undo", { night, project: project ?? null }),
  sleepFileHeld: (night: string, project: string) =>
    invoke<{ created: number; updated: number; facts: number }>("sleep_file_held", { night, project }),
  deleteNight: (id: string) => invoke<void>("delete_night", { id }),
  getSleepSettings: () => invoke<SleepSettings>("get_sleep_settings"),
  saveSleepSettings: (settings: SleepSettings) => invoke<SleepSettings>("save_sleep_settings", { settings }),
  activityNow: () => invoke<ActivityNow>("activity_now"),
  activityStop: (id: string) => invoke<boolean>("activity_stop", { id }),
  activityFeed: () => invoke<ActivityFeed>("activity_feed"),
  /** Today's work and what waits. `dayStart` is local midnight in Unix milliseconds. */
  roostFeed: (dayStart: number) => invoke<RoostWork[]>("roost_feed", { dayStart }),
  roostBoard: (dayStart: number) => invoke<RoostBoard>("roost_board", { dayStart }),
  /** The projects a card can be for, and which are hidden. */
  roostProjects: () => invoke<RoostBoard["projects"]>("roost_projects"),
  /** Says that the person wants a card next, or takes that back. */
  roostCardReady: (card: string, ready: boolean) => invoke<void>("roost_card_ready", { card, ready }),
  /** Hides a project from the board, the menu and Today, or brings it back. */
  roostHideProject: (id: string, hidden: boolean) => invoke<void>("roost_hide_project", { id, hidden }),
  /** Keeps who should build, test or review a card. With no `card`, all of them; with nobody, the choice goes. */
  roostChooseCrew: (card: string, job: RoostJob, who: string[]) => invoke<void>("roost_choose_crew", { card, job, who }),
  /** Writes a card of the person's own, or changes it. Says its number. */
  roostSaveCard: (number: number | null, title: string, note: string, project: string | null) => invoke<number>("roost_save_card", { number, title, note, project }),
  roostFinishCard: (number: number, done: boolean) => invoke<void>("roost_finish_card", { number, done }),
  roostDeleteCard: (number: number) => invoke<void>("roost_delete_card", { number }),
  /** What would start on a card. Starts nothing. */
  roostStartPlan: (card: string, job: RoostStartJob, tool: RoostStarter) => invoke<RoostPlan>("roost_start_plan", { card, job, tool }),
  /** Starts it, if this plan is still what would happen. */
  roostStart: (plan: RoostPlan) => invoke<void>("roost_start", { plan }),
  /** Writes down who the person takes a card to. It starts nothing. */
  roostHand: (card: string, to: RoostCloud) => invoke<void>("roost_hand", { card, to }),
  roostHandBack: (card: string) => invoke<void>("roost_hand_back", { card }),
  roostHands: () => invoke<{ id: RoostCloud; on: boolean }[]>("roost_hands"),
  roostSetHand: (id: RoostCloud, on: boolean) => invoke<void>("roost_set_hand", { id, on }),
  roostStop: (session: string) => invoke<void>("roost_stop", { session }),
  roostCopies: () => invoke<RoostCopy[]>("roost_copies"),
  /** Refuses while somebody is there, or when something isn't committed. */
  roostRemoveCopy: (folder: string) => invoke<void>("roost_remove_copy", { folder }),
  roostTools: () => invoke<RoostTool[]>("roost_tools"),
  roostSetAlerts: (id: string, on: boolean) => invoke<void>("roost_set_alerts", { id, on }),
  /** Lets the person allow or deny Claude Code's commands in Roost. */
  roostSetAnswers: (id: string, on: boolean) => invoke<void>("roost_set_answers", { id, on }),
  /** A yes or a no to the one request that `id` names. */
  roostAnswer: (id: string, yes: boolean) => invoke<void>("roost_answer", { id, yes }),
  /** Adds a rule for the command that `id` asks about, then answers yes. */
  roostRememberAndAnswer: (id: string) => invoke<void>("roost_remember_and_answer", { id }),
  /** Every "Always allow" rule Roost has added. */
  roostRemembered: () => invoke<RoostRemembered[]>("roost_remembered"),
  /** Removes a rule, from Claude Code's own settings and from this list. */
  roostForget: (id: string) => invoke<void>("roost_forget", { id }),
  roostSetTool: (id: string, on: boolean) => invoke<void>("roost_set_tool", { id, on }),
  /** The folder where any tool can leave notes. */
  roostNotesFolder: () => invoke<string>("roost_notes_folder"),
  /** Brings forward the app a session runs in. */
  roostGoTo: (source: string, session: string) => invoke<void>("roost_go_to", { source, session }),
  activitySeen: () => invoke<void>("activity_seen"),
  activityClear: () => invoke<string[]>("activity_clear"),
  activityUndoClear: (ids: string[]) => invoke<void>("activity_undo_clear", { ids }),
  activityAllowQuit: () => invoke<void>("activity_allow_quit"),
  sleepActivity: () => invoke<void>("sleep_activity"),
  setChatDreams: (chat: string, dream: boolean) => invoke<SleepSettings>("set_chat_dreams", { chat, dream }),
  /** Plans the start from the goal and folder: a brief and up to three first steps. */
  kickoffProject: (id: string, model: string | null) => invoke<{ project: Project; brief: string }>("kickoff_project", { id, model }),
  createSynthesisTask: (id: string, project: string, title: string, action: string) => invoke<Thread>("create_synthesis_task", { id, project, title, action }),
  listThreads: (project: string) => invoke<Thread[]>("list_threads", { project }),
  startThread: (project: string, title: string | null, brief: string, queued: boolean, model: string | null) =>
    invoke<Thread>("start_thread", { project, title, brief, queued, isolate: true, model }),
  resumeThread: (id: string) => invoke<Thread>("resume_thread", { id }),
  nextThread: (project: string) => invoke<Thread | null>("next_thread", { project }),
  finishThread: (id: string, cancelled: boolean, failed: boolean) => invoke<Thread | null>("finish_thread", { id, cancelled, failed }),
  mergeThread: (id: string) => invoke<Thread>("merge_thread", { id }),
  discardThread: (id: string) => invoke<Thread>("discard_thread", { id }),
  deskMessages: (project: string) => invoke<DeskMessage[]>("desk_messages", { project }),
  deskSend: (project: string, text: string, model: string | null) => invoke<DeskTurn>("desk_send", { project, text, model }),
  deskDecide: (message: string, index: number, accept: boolean, queueOnly = false) =>
    invoke<DeskMessage>("desk_decide", { message, index, accept, queueOnly }),
  clearDesk: (project: string) => invoke<void>("clear_desk", { project }),
  setProjectStyle: (project: string, style: ProjectStyle, coordinatorModel: string | null) =>
    invoke<Project>("set_project_style", { project, style, coordinatorModel }),
  ratchetMenu: () => invoke<CharterMenu>("ratchet_menu"),
  ratchetGet: (project: string) => invoke<Ratchet | null>("ratchet_get", { project }),
  /** Starts the honing session; suggestions are tailored when a model answers. */
  ratchetBegin: (project: string, rough: string, model: string | null) => invoke<Ratchet>("ratchet_begin", { project, rough, model }),
  ratchetAnswer: (project: string, index: number, text: string) => invoke<Ratchet>("ratchet_answer", { project, index, text }),
  ratchetDraft: (project: string, model: string | null) => invoke<Ratchet>("ratchet_draft", { project, model }),
  ratchetUpdate: (project: string, charter: Charter) => invoke<Ratchet>("ratchet_update", { project, charter }),
  ratchetApprove: (project: string) => invoke<Ratchet>("ratchet_approve", { project }),
  ratchetReset: (project: string) => invoke<void>("ratchet_reset", { project }),
  ratchetDetect: (project: string) => invoke<DetectedCommands>("ratchet_detect", { project }),
  /** Runs the charter's commands on main in a separate copy; resolves when they finish. */
  ratchetMeasure: (project: string) => invoke<Measurement>("ratchet_measure", { project }),
  ratchetMeasurement: (project: string) => invoke<Measurement | null>("ratchet_measurement", { project }),
  /** Suggest Ideas: the worker model proposes tests and perf items. */
  ratchetIdeas: (project: string) => invoke<Backlog>("ratchet_ideas", { project }),
  ratchetBacklog: (project: string) => invoke<Backlog>("ratchet_backlog", { project }),
  /** Gathers ideas from repairs, bench misses and stuck goals, checked against the charter. */
  ratchetBacklogCollect: (project: string) => invoke<Backlog>("ratchet_backlog_collect", { project }),
  ratchetItemAdd: (project: string, input: BacklogInput) => invoke<BacklogItem>("ratchet_item_add", { project, input }),
  ratchetItemEdit: (id: string, input: BacklogInput) => invoke<BacklogItem>("ratchet_item_edit", { id, input }),
  ratchetItemAct: (id: string, action: BacklogAction, note: string | null) => invoke<BacklogItem>("ratchet_item_act", { id, action, note }),
  ratchetItemDelete: (id: string) => invoke<void>("ratchet_item_delete", { id }),
  ratchetStatus: (project: string) => invoke<RatchetStatus>("ratchet_status", { project }),
  /** What a cycle did, step by step, and is doing now. Empty when it has no log. */
  ratchetLog: (id: string) => invoke<RatchetLogLine[]>("ratchet_log", { id }),
  ratchetOverview: () => invoke<RatchetOverview>("ratchet_overview"),
  /** Cycles newest first: one project's, or every project's when null. */
  ratchetLogbook: (project: string | null) => invoke<RatchetLogEntry[]>("ratchet_logbook", { project }),
  /** Starts a run in the background; `ratchet-changed` events follow. */
  ratchetRun: (project: string, options: { cycles?: number; hours?: number }) => invoke<void>("ratchet_run", { project, options }),
  ratchetStop: () => invoke<void>("ratchet_stop"),
  ratchetApply: (id: string) => invoke<RatchetCycle>("ratchet_apply", { id }),
  ratchetDiscard: (id: string) => invoke<RatchetCycle>("ratchet_discard", { id }),
  ratchetDigest: (project: string, days?: number) => invoke<RatchetDigest>("ratchet_digest", { project, days: days ?? null }),
  ratchetNightPlan: (project: string) => invoke<RatchetNightPlan | null>("ratchet_night_plan", { project }),
  ratchetSetNightly: (project: string, on: boolean) => invoke<void>("ratchet_set_nightly", { project, on }),
  dismissStarter: (id: string, index: number) => invoke<Project>("dismiss_starter", { id, index }),
  getBrief: (id: string) => invoke<string>("get_brief", { id }),
  saveBrief: (id: string, text: string) => invoke<void>("save_brief", { id, text }),
  projectContext: (id: string, model: string | null) => invoke<ContextReport>("project_context", { id, model }),
  projectUsage: (id: string) => invoke<ProjectUsage>("project_usage", { id }),
  projectUsageBreakdown: (id: string) => invoke<UsageBreakdown>("project_usage_breakdown", { id }),
  projectLibrary: (id: string) => invoke<LibraryItem[]>("project_library", { id }),
  getWiki: (project: string) => invoke<WikiInfo>("get_wiki", { project }),
  setWikiEnabled: (project: string, enabled: boolean) => invoke<WikiInfo>("set_wiki_enabled", { project, enabled }),
  readWikiPage: (project: string, path: string) => invoke<string>("read_wiki_page", { project, path }),
  saveWikiPage: (project: string, path: string, content: string) =>
    invoke<void>("save_wiki_page", { project, path, content }),
  deleteWikiPage: (project: string, path: string) => invoke<void>("delete_wiki_page", { project, path }),
  addWikiSources: (project: string, files: Attachment[]) => invoke<string[]>("add_wiki_sources", { project, files }),
  setSkillInvocation: (name: string, mode: "auto" | "manual") => invoke<void>("set_skill_invocation", { name, mode }),
  previewSkillPack: (source: string, workspace: string | null) =>
    invoke<PackPreview>("preview_skill_pack", { source, workspace }),
  readSkillPackFile: (staging: string, path: string) => invoke<string>("read_skill_pack_file", { staging, path }),
  installSkillPack: (staging: string, skills: string[]) =>
    invoke<PackManifest>("install_skill_pack", { staging, skills }),
  discardSkillPack: (staging: string) => invoke<void>("discard_skill_pack", { staging }),
  checkSkillPackUpdate: (id: string) => invoke<PackUpdateCheck>("check_skill_pack_update", { id }),
  previewSkillPackUpdate: (id: string, workspace: string | null) =>
    invoke<PackPreview>("preview_skill_pack_update", { id, workspace }),
  removeSkillPack: (id: string) => invoke<void>("remove_skill_pack", { id }),
  listPlugins: () => invoke<PluginView[]>("list_plugins"),
  previewPlugin: (source: string) => invoke<PluginPreview>("preview_plugin", { source }),
  readPluginFile: (staging: string | null, local: string | null, path: string) =>
    invoke<string>("read_plugin_file", { staging, local, path }),
  tryPluginServer: (staging: string | null, local: string | null, server: string, config: PluginConfig = {}) =>
    invoke<TriedServer>("try_plugin_server", { staging, local, server, config }),
  installPlugin: (staging: string | null, local: string | null, choice: PluginChoice) =>
    invoke<InstalledPlugin>("install_plugin", { staging, local, choice }),
  configurePlugin: (id: string, config: PluginConfig) =>
    invoke<InstalledPlugin>("configure_plugin", { id, config }),
  discardPluginPreview: (staging: string) => invoke<void>("discard_plugin_preview", { staging }),
  setPluginEnabled: (id: string, enabled: boolean) => invoke<void>("set_plugin_enabled", { id, enabled }),
  setPluginSkills: (id: string, enabled: boolean) => invoke<void>("set_plugin_skills", { id, enabled }),
  setPluginServer: (id: string, server: string, enabled: boolean) =>
    invoke<void>("set_plugin_server", { id, server, enabled }),
  setPluginAgents: (id: string, enabled: boolean) => invoke<void>("set_plugin_agents", { id, enabled }),
  setPluginHooks: (id: string, enabled: boolean) => invoke<void>("set_plugin_hooks", { id, enabled }),
  setPluginScope: (id: string, scope: PluginScope) => invoke<InstalledPlugin>("set_plugin_scope", { id, scope }),
  setPluginInProject: (id: string, project: string, on: boolean) =>
    invoke<InstalledPlugin>("set_plugin_in_project", { id, project, on }),
  pluginBudget: (project: string | null, model: string | null) =>
    invoke<PluginBudget>("plugin_budget", { project, model }),
  pluginSuggestions: (project: string) => invoke<PluginSuggestion[]>("plugin_suggestions", { project }),
  listPluginPanels: (chat: string | null) => invoke<PanelEntry[]>("list_plugin_panels", { chat }),
  openPluginPanel: (chat: string | null, plugin: string, panel: string) =>
    invoke<string>("open_plugin_panel", { chat, plugin, panel }),
  pluginPanelTool: (chat: string | null, plugin: string, tool: string, args: Record<string, unknown>, approved: boolean) =>
    invoke<{ ok: boolean; output: string; needsApproval: boolean; tool: string }>("plugin_panel_tool", {
      chat,
      plugin,
      tool,
      arguments: args,
      approved,
    }),
  /** What the menu bar's menu shows: the model new chats use, the models to pick from, unseen releases. */
  setMenuContext: (context: { model: string; models: { key: string; name: string }[]; newModels: number; auto: boolean; noTools: boolean }) =>
    invoke<void>("set_menu_context", { context }),
  listMarketplaces: () => invoke<Marketplace[]>("list_marketplaces"),
  addMarketplace: (source: string) => invoke<Marketplace>("add_marketplace", { source }),
  refreshMarketplace: (name: string) => invoke<Marketplace>("refresh_marketplace", { name }),
  removeMarketplace: (name: string) => invoke<void>("remove_marketplace", { name }),
  previewMarketplacePlugin: (marketplace: string, plugin: string) =>
    invoke<PluginPreview>("preview_marketplace_plugin", { marketplace, plugin }),
  checkPluginUpdates: () => invoke<PluginUpdates>("check_plugin_updates"),
  restartPlugin: (id: string) => invoke<void>("restart_plugin", { id }),
  removePlugin: (id: string, keepData: boolean) => invoke<void>("remove_plugin", { id, keepData }),
  checkPluginUpdate: (id: string) => invoke<PackUpdateCheck>("check_plugin_update", { id }),
  previewPluginUpdate: (id: string) => invoke<PluginPreview>("preview_plugin_update", { id }),
  testHook: (id: string, workspace: string | null) =>
    invoke<HookTestResult>("test_hook", { id, workspace }),
  listMcpServers: () => invoke<McpServer[]>("list_mcp_servers"),
  addMcpServer: (server: {
    name: string;
    commandLine?: string;
    env?: Record<string, string>;
    url?: string;
    headers?: Record<string, string>;
    authToken?: string;
  }) => invoke<void>("add_mcp_server", server),
  importMcpServers: (json: string) => invoke<number>("import_mcp_servers", { json }),
  setMcpServerEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_mcp_server_enabled", { id, enabled }),
  restartMcpServer: (id: string) => invoke<void>("restart_mcp_server", { id }),
  removeMcpServer: (id: string) => invoke<void>("remove_mcp_server", { id }),
  renameConversation: (id: string, title: string) =>
    invoke<void>("rename_conversation", { id, title }),
  deleteConversation: (id: string) => invoke<void>("delete_conversation", { id }),
  systemRam: () => invoke<number | null>("system_ram"),
  machineFacts: () => invoke<MachineFacts>("machine_facts"),
  firstRunPlan: () => invoke<FirstRunPlan>("first_run_plan"),
  detectLocalServers: () => invoke<FoundServer[]>("detect_local_servers"),
  firstRunFailure: (message: string) => invoke<FirstRunFailure>("first_run_failure", { message }),
  scanLocalModels: () => invoke<LocalScan>("scan_local_models"),
  /** Links a scanned GGUF into the built-in engine; returns the engine's name for it. */
  adoptLocalModel: (id: string) => invoke<string>("adopt_local_model", { id }),
  /** Adds or removes a folder the scan looks in; returns a fresh scan. */
  setModelFolder: (path: string, included: boolean) => invoke<LocalScan>("set_model_folder", { path, included }),
  engineStatus: () => invoke<LlamaStatus>("engine_status"),
  engineAddModel: (path: string) => invoke<string>("engine_add_model", { path }),
  /** What deleting a model would free. Changes nothing. */
  modelRemoval: (key: string) => invoke<ModelRemoval>("model_removal", { key }),
  /** Deletes a model of the built-in engine or of Ollama. */
  deleteModel: (key: string) => invoke<void>("delete_model", { key }),
  downloadedExtras: () => invoke<DownloadedExtra[]>("downloaded_extras"),
  deleteDownloadedExtra: (id: string) => invoke<void>("delete_downloaded_extra", { id }),
  engineRestart: () => invoke<void>("engine_restart"),
  /** Downloads into the built-in engine and restarts it; resolves to the engine's model name. */
  engineDownload: (request: GgufRequest, onEvent: (e: EngineDownloadEvent) => void) => {
    const channel = new Channel<EngineDownloadEvent>();
    channel.onmessage = onEvent;
    return invoke<string>("engine_download", { request, onEvent: channel });
  },
  engineCancelDownload: () => invoke<void>("engine_cancel_download"),
  enginePartialBytes: (request: GgufRequest) => invoke<number>("engine_partial_bytes", { request }),
  modelsLocationStatus: () => invoke<ModelsLocationStatus>("models_location_status"),
  modelsLocationPreview: (path: string | null) => invoke<ModelsMovePreview>("models_location_preview", { path }),
  modelsLocationApply: (path: string | null, onEvent: (e: ModelsMoveEvent) => void) => {
    const channel = new Channel<ModelsMoveEvent>();
    channel.onmessage = onEvent;
    return invoke<ModelsLocationStatus>("models_location_apply", { path, onEvent: channel });
  },
  modelsLocationCancel: () => invoke<void>("models_location_cancel"),
  modelsLocationRemoveOld: () => invoke<ModelsLocationStatus>("models_location_remove_old"),
  modelsLocationKeepOld: () => invoke<ModelsLocationStatus>("models_location_keep_old"),
  getMemorySettings: () => invoke<MemorySettings>("get_memory_settings"),
  saveMemorySettings: (settings: MemorySettings) => invoke<MemorySettings>("save_memory_settings", { settings }),
  listMemories: () => invoke<Memory[]>("list_memories"),
  addMemory: (text: string) => invoke<Memory>("add_memory", { text }),
  updateMemory: (id: string, text: string) => invoke<void>("update_memory", { id, text }),
  deleteMemory: (id: string) => invoke<void>("delete_memory", { id }),
  clearMemories: () => invoke<void>("clear_memories"),
  pinMemory: (id: string, pinned: boolean) => invoke<void>("pin_memory", { id, pinned }),
  scopeMemory: (id: string, projectId: string | null) => invoke<void>("scope_memory", { id, projectId }),
  contextRecord: (messageId: string) => invoke<ContextRecord | null>("context_record", { messageId }),
  contextChips: (conversationId: string) => invoke<ContextChip[]>("context_chips", { conversationId }),
  omitFromChat: (conversationId: string, kind: string, reference: string) =>
    invoke<void>("omit_from_chat", { conversationId, kind, reference }),
  listProjects: () => invoke<Project[]>("list_projects"),
  /** With `wiki`, also starts the project's wiki, its overview page taken from the instructions. */
  /** Creates a project with its wiki on and a seed brief. */
  createProject: (draft: ProjectDraft) => invoke<Project>("create_project", { draft }),
  /** A 2 to 4 word name for a long project name: the model's when it can, a heuristic's when not. Never fails. */
  shortProjectName: (text: string, goal: string, model: string | null) =>
    invoke<ShortName>("short_project_name", { text, goal, model }),
  updateProject: (id: string, draft: ProjectDraft) => invoke<Project>("update_project", { id, draft }),
  /** Deletes the project and its wiki, and its chats with `deleteChats`. Never touches its folder on disk. */
  deleteProject: (id: string, deleteChats = false) =>
    invoke<{ chatsDeleted: number; chatsKept: number }>("delete_project", { id, deleteChats }),
  setChatProject: (chat: string, project: string | null) => invoke<void>("set_chat_project", { chat, project }),
  newProjectChat: (project: string, model: string | null) => invoke<Conversation>("new_project_chat", { project, model }),
  getQuickAsk: () => invoke<QuickAskView>("get_quick_ask"),
  setQuickAsk: (settings: QuickAskSettings) => invoke<QuickAskView>("set_quick_ask", { settings }),
  /** `assistant` answers as that one, saved or not, instead of as the panel. */
  quickAsk: (id: string, model: string, messages: QuickMessage[], onEvent: (e: QuickEvent) => void, assistant?: Profile | null, panel = false) => {
    const channel = new Channel<QuickEvent>();
    channel.onmessage = onEvent;
    return invoke<void>("quick_ask", { id, model, messages, assistant: assistant ?? null, panel, onEvent: channel });
  },
  cancelQuickAsk: (id: string) => invoke<void>("cancel_quick_ask", { id }),
  hideQuickAsk: () => invoke<void>("hide_quick_ask"),
  /** Keeps the panel open when another app comes forward. */
  pinQuickAsk: (on: boolean) => invoke<void>("pin_quick_ask", { on }),
  /** The assistant the menu bar opened the panel with: its id, "pip", or null when it said nobody. */
  quickAskFor: () => invoke<string | null>("quick_ask_for"),
  quickAskToChat: (model: string, messages: QuickMessage[], assistant: string | null) => invoke<string>("quick_ask_to_chat", { model, messages, assistant }),
  setRunningChats: (chats: { id: string; title: string }[]) => invoke<void>("set_running_chats", { chats }),
  readAttachment: (name: string, data: string) => invoke<Attachment>("read_attachment", { name, data }),
  searchMentions: (conversationId: string | null, workspace: string | null, query: string) =>
    invoke<MentionHit[]>("search_mentions", { conversationId, workspace, query }),
  /** Reads one `@` mention, cut to fit the model's window. `used` is what the others already take, in characters. */
  readMention: (
    where: { conversationId: string | null; workspace: string | null; projectId: string | null; model: string },
    kind: "path" | "project" | "recipe",
    id: string,
    used: number,
  ) => invoke<Attachment>("read_mention", { ...where, kind, id, used }),
  searchChats: (query: string) => invoke<SearchHit[]>("search_chats", { query }),
  setChatPinned: (id: string, pinned: boolean) => invoke<void>("set_chat_pinned", { id, pinned }),
  setChatArchived: (id: string, archived: boolean) => invoke<void>("set_chat_archived", { id, archived }),
  writeChatTitle: (id: string) => invoke<string | null>("write_chat_title", { id }),
  getAutoTitles: () => invoke<boolean>("get_auto_titles"),
  setAutoTitles: (on: boolean) => invoke<void>("set_auto_titles", { on }),
  getUsageSharing: () => invoke<UsageSharingView>("get_usage_sharing"),
  setUsageSharing: (on: boolean) => invoke<UsageSharingView>("set_usage_sharing", { on }),
  /** Turns sharing off and deletes every report this Mac sent. */
  forgetUsage: () => invoke<UsageSharingView>("forget_usage"),
  getUpdateSettings: () => invoke<{ checkAutomatically: boolean; downloadAutomatically: boolean }>("get_update_settings"),
  setUpdateSettings: (checkAutomatically: boolean, downloadAutomatically: boolean) =>
    invoke<{ checkAutomatically: boolean; downloadAutomatically: boolean }>("set_update_settings", {
      checkAutomatically,
      downloadAutomatically,
    }),
  checkForUpdate: (manual: boolean) =>
    invoke<{
      status: string;
      currentVersion: string;
      version: string | null;
      notes: string | null;
      downloaded: boolean;
      message: string | null;
    }>("check_for_update", { manual }),
  downloadUpdate: () =>
    invoke<{
      status: string;
      currentVersion: string;
      version: string | null;
      notes: string | null;
      downloaded: boolean;
      message: string | null;
    }>("download_update"),
  installUpdate: () => invoke<void>("install_update"),
  cliStatus: () => invoke<CliStatus>("cli_status"),
  installCliTool: (user: boolean) => invoke<CliStatus>("install_cli_tool", { user }),
  uninstallCliTool: () => invoke<CliStatus>("uninstall_cli_tool"),
  updaterBusy: () => invoke<{ busy: boolean; message: string | null }>("updater_busy"),
  listMessages: (conversationId: string) =>
    invoke<Message[]>("list_messages", { conversationId }),
  /** Stores the turn that starts at this user message so it can be sent again. */
  branchTurn: (conversationId: string, messageId: string) =>
    invoke<string>("branch_turn", { conversationId, messageId }),
  switchVersion: (conversationId: string, branchId: string) =>
    invoke<Message[]>("switch_version", { conversationId, branchId }),
  turnVersions: (conversationId: string) =>
    invoke<TurnVersions[]>("turn_versions", { conversationId }),
  /** A new chat holding this one up to and including a message. */
  branchChat: (conversationId: string, messageId: string) =>
    invoke<Conversation>("branch_chat", { conversationId, messageId }),
  cancelGeneration: (conversationId: string) =>
    invoke<void>("cancel_generation", { conversationId }),
  exploreLibrary: () => invoke<ExplorePage>("explore_library"),
  hubSearch: (query: string, sort: HubSort, refresh: boolean) => invoke<HubPage>("hub_search", { query, sort, refresh }),
  modelReleases: (watchlist?: string[]) => invoke<ReleaseFeed>("model_releases", { watchlist: watchlist ?? null }),
  releaseWatchlistDefault: () => invoke<string[]>("release_watchlist_default"),
  modelDetail: (id: string) => invoke<ModelProfile>("model_detail", { id }),
  listExplainers: () => invoke<Explainer[]>("list_explainers"),
  compareSpecs: (ids: string[]) => invoke<SpecRow[]>("compare_specs", { ids }),
  saveComparisonProbe: (prompt: string) => invoke<ProbeSummary>("save_comparison_probe", { prompt }),
  /** False when someone stopped it. */
  pullModel: (name: string, onEvent: (e: PullEvent) => void) => {
    const channel = new Channel<PullEvent>();
    channel.onmessage = onEvent;
    return invoke<boolean>("pull_model", { name, onEvent: channel });
  },
  listProbes: () => invoke<ProbeSummary[]>("list_probes"),
  probeDirectory: () => invoke<string>("probe_directory"),
  /** Null when someone stopped it: then nothing was saved. */
  runProbes: (
    probeIds: string[],
    models: string[],
    onEvent: (e: ProbeEvent) => void,
  ) => {
    const channel = new Channel<ProbeEvent>();
    channel.onmessage = onEvent;
    return invoke<ProbeSession | null>("run_probes", { probeIds, models, onEvent: channel });
  },
  listProbeSessions: () => invoke<ProbeSession[]>("list_probe_sessions"),
  getProbeSession: (id: string) => invoke<ProbeSession>("get_probe_session", { id }),
  /** Null when someone stopped it: then nothing was saved. */
  runLab: (spec: LabSpec, onEvent: (event: LabEvent) => void) => {
    const channel = new Channel<LabEvent>();
    channel.onmessage = onEvent;
    return invoke<LabExperiment | null>("run_lab", { spec, onEvent: channel });
  },
  /** Null when someone stopped it: then the earlier results are back. */
  rerunLab: (id: string, onEvent: (event: LabEvent) => void) => {
    const channel = new Channel<LabEvent>();
    channel.onmessage = onEvent;
    return invoke<LabExperiment | null>("rerun_lab", { id, onEvent: channel });
  },
  listLabExperiments: () => invoke<LabExperimentSummary[]>("list_lab_experiments"),
  getLabExperiment: (id: string) => invoke<LabExperiment>("get_lab_experiment", { id }),
  cloneLabExperiment: (id: string, edits: LabCloneEdits) =>
    invoke<LabExperiment>("clone_lab_experiment", { id, edits }),
  inspectConversation: (conversationId: string) =>
    invoke<TraceView>("inspect_conversation", { conversationId }),
  listConversationTraces: (conversationId: string) =>
    invoke<TraceHead[]>("list_conversation_traces", { conversationId }),
  listRuns: () => invoke<RunSummary[]>("list_runs"),
  getTrace: (id: string) => invoke<TraceView>("get_trace", { id }),
  exportTrace: (id: string) => invoke<string>("export_trace", { id }),
  listFailures: () => invoke<FailureHit[]>("list_failures"),
  runRecallMap: (model: string, onEvent: (event: RecallEvent) => void) => {
    const channel = new Channel<RecallEvent>();
    channel.onmessage = onEvent;
    return invoke<RecallRun>("run_recall_map", { model, onEvent: channel });
  },
  cancelRecallMap: () => invoke<void>("cancel_recall_map"),
  latestRecallMap: () => invoke<RecallRun | null>("latest_recall_map"),
  modelFingerprint: (model: string) => invoke<Fingerprint>("model_fingerprint", { model }),
  fingerprintPlan: (model: string) => invoke<FingerprintPlan>("fingerprint_plan", { model }),
  lineageGraph: (focus: string | null) => invoke<LineageGraph>("lineage_graph", { focus }),
  listPacks: () => invoke<PackInfo[]>("list_packs"),
  previewPack: (path: string) => invoke<PackInfo>("preview_pack", { path }),
  importPackFolder: (path: string) => invoke<PackInfo>("import_pack_folder", { path }),
  importPackGit: (url: string) => invoke<PackInfo>("import_pack_git", { url }),
  setPackEnabled: (id: string, enabled: boolean) => invoke<void>("set_pack_enabled", { id, enabled }),
  updatePack: (id: string) => invoke<PackInfo>("update_pack", { id }),
  removePack: (id: string) => invoke<void>("remove_pack", { id }),
  listCards: () => invoke<CardSummary[]>("list_cards"),
  getCard: (id: string) => invoke<ExperimentCard>("get_card", { id }),
  saveProbeCard: (sessionId: string) => invoke<ExperimentCard>("save_probe_card", { sessionId }),
  saveBakeoffCard: (bakeoffId: string) => invoke<ExperimentCard>("save_bakeoff_card", { bakeoffId }),
  saveLabCard: (experimentId: string) => invoke<ExperimentCard>("save_lab_card", { experimentId }),
  runProve: (
    models: string[],
    repeats: number,
    suite: "quick" | "full",
    resume: boolean,
    onEvent: (event: ProveEvent) => void,
  ) => {
    const channel = new Channel<ProveEvent>();
    channel.onmessage = onEvent;
    return invoke<ProveReport>("run_prove", { models, repeats, suite, resume, onEvent: channel });
  },
  cancelProve: () => invoke<void>("cancel_prove"),
  latestProve: () => invoke<ProveReport | null>("latest_prove"),
  saveProveCard: () => invoke<ExperimentCard>("save_prove_card"),
  importCard: (json: string) => invoke<ExperimentCard>("import_card", { json }),
  exportCard: (id: string) => invoke<string>("export_card", { id }),
  deleteCard: (id: string) => invoke<void>("delete_card", { id }),
  /** Null when someone stopped it. */
  rerunCard: (id: string) => invoke<RerunReport | null>("rerun_card", { id }),
  leaderboard: () => invoke<BoardRow[]>("leaderboard"),
  recordPredictions: (sessionId: string, guesses: { probeId: string; model: string }[]) =>
    invoke<Intuition>("record_predictions", { sessionId, guesses }),
  intuition: () => invoke<Intuition>("intuition"),
  recordTokenGuess: (guess: string, choices: string[]) =>
    invoke<TokenGuessReport>("record_token_guess", { guess, choices }),
  sessionGuesses: (sessionId: string) => invoke<GradedGuess[]>("session_guesses", { sessionId }),
  writeExport: (path: string, data: number[]) => invoke<void>("write_export", { path, data }),
  gitInfo: (workspace: string) => invoke<GitInfo>("git_info", { workspace }),
  phoneStatus: () => invoke<PhoneStatus>("phone_status"),
  phoneTurn: (on: boolean) => invoke<PhoneStatus>("phone_turn", { on }),
  phoneInvite: () => invoke<PhoneStatus>("phone_invite"),
  phoneUninvite: () => invoke<PhoneStatus>("phone_uninvite"),
  phoneConfirm: (yes: boolean) => invoke<PhoneStatus>("phone_confirm", { yes }),
  phoneAway: (on: boolean, relay: string) => invoke<PhoneStatus>("phone_away", { on, relay }),
  phoneAwake: (on: boolean) => invoke<PhoneStatus>("phone_awake", { on }),
  phoneAnswers: () => invoke<PhoneAnswers>("phone_answers"),
  phoneLetAnswer: (on: boolean) => invoke<PhoneAnswers>("phone_let_answer", { on }),
  phoneLetStart: (on: boolean) => invoke<PhoneAnswers>("phone_let_start", { on }),
  phoneTailscale: () => invoke<Tailscale>("phone_tailscale"),
  /** Brings Tailscale's window to the front. False when it has none. */
  phoneTailscaleShow: () => invoke<boolean>("phone_tailscale_show"),
  phoneRemove: (id: string) => invoke<PhoneStatus>("phone_remove", { id }),
  getGitPractices: () => invoke<GitPractices>("get_git_practices"),
  saveGitPractices: (settings: GitSettings) => invoke<GitSettings>("save_git_practices", { settings }),
  getConnectedApps: () => invoke<ConnectedApps>("get_connected_apps"),
  connectApp: (app: ConnectedAppId) => invoke<ConnectedApps>("connect_app", { app }),
  disconnectApp: (app: ConnectedAppId) => invoke<ConnectedApps>("disconnect_app", { app }),
  /** Resolves when the person has signed in in their browser, or stopped. */
  connectWebApp: (id: WebAppId) => invoke<ConnectedApps>("connect_web_app", { id }),
  cancelWebSignIn: () => invoke<void>("cancel_web_sign_in"),
  retryWebApp: (id: WebAppId) => invoke<ConnectedApps>("retry_web_app", { id }),
  disconnectWebApp: (id: WebAppId) => invoke<ConnectedApps>("disconnect_web_app", { id }),
  openAppPrivacy: (app: ConnectedAppId) => invoke<void>("open_app_privacy", { app }),
  getComputerUse: () => invoke<ComputerUseView>("get_computer_use"),
  saveComputerUse: (settings: ComputerUseSettings) => invoke<ComputerUseSettings>("save_computer_use", { settings }),
  requestAccessibility: () => invoke<void>("request_accessibility"),
  requestScreenRecording: () => invoke<void>("request_screen_recording"),
  createWorktree: (workspace: string, name: string, conversationId: string | null) =>
    invoke<Worktree>("create_worktree", { workspace, name, conversationId }),
  removeWorktree: (workspace: string) => invoke<void>("remove_worktree", { workspace }),
  exportTranscript: (conversationId: string, options?: TranscriptOptions) =>
    invoke<Transcript>("export_transcript", { conversationId, options: options ?? null }),
  forkTrace: (traceId: string, stepIndex: number, edits: ForkEdits) =>
    invoke<TraceView>("fork_trace", { traceId, stepIndex, edits }),
  stageFork: (traceId: string) => invoke<ChangesetView>("stage_fork", { traceId }),
  goalSuggestions: (workspace: string) => invoke<GoalSuggestions>("goal_suggestions", { workspace }),
  goalFolders: (conversationId: string | null, workspace: string | null, objective: string) =>
    invoke<GoalFolderChoices>("goal_folders", { conversationId, workspace, objective }),
  setProjectFolder: (projectId: string, folder: string) => invoke<Project>("set_project_folder", { projectId, folder }),
  createGoal: (conversationId: string, spec: GoalSpec) => invoke<Goal>("create_goal", { conversationId, spec }),
  runGoal: (goalId: string, model: string, onEvent: (e: GoalEvent) => void, moreTurns?: number) => {
    const channel = new Channel<GoalEvent>();
    channel.onmessage = onEvent;
    return invoke<Goal>("run_goal", { goalId, model, moreTurns: moreTurns ?? null, onEvent: channel });
  },
  stopGoal: (conversationId: string) => invoke<boolean>("stop_goal", { conversationId }),
  goalForConversation: (conversationId: string) =>
    invoke<Goal | null>("goal_for_conversation", { conversationId }),
  goalDiff: (goalId: string) => invoke<GoalDiff>("goal_diff", { goalId }),
  mergeGoal: (goalId: string) => invoke<Goal>("merge_goal", { goalId }),
  discardGoal: (goalId: string) => invoke<Goal>("discard_goal", { goalId }),
  sendMessage: (
    conversationId: string,
    model: string,
    content: string,
    useTools: boolean,
    onEvent: (e: ChatEvent) => void,
    images: string[] = [],
    attachments: Attachment[] = [],
    /** Who answers this message instead of the chat's assistant. "" is Pip. */
    guest?: string,
    /** True lets Pip pick the model, false takes the chat off Auto. Left out, `model` answers this once. */
    auto?: boolean,
    /** Sends this one message to `model`. The chat keeps its own. */
    oneJob?: boolean,
    /** Said in a conversation: the answer is short and read aloud. */
    spoken?: boolean,
  ) => {
    const channel = new Channel<ChatEvent>();
    channel.onmessage = onEvent;
    return invoke<void>("send_message", {
      conversationId,
      model,
      content,
      useTools,
      images,
      attachments,
      guest,
      auto,
      oneJob,
      spoken,
      onEvent: channel,
    });
  },
  autoChoices: (conversationId: string) => invoke<AutoPick[]>("auto_choices", { conversationId }),
  getAutoCare: () => invoke<AutoCare>("get_auto_care"),
  setAutoCare: (care: AutoCare) => invoke<AutoCare>("set_auto_care", { care }),
  listRecipes: () => invoke<RecipeInfo[]>("list_recipes"),
  validateRecipe: (id: string) => invoke<{ ok: boolean; issues: { level: string; message: string; field?: string; plain?: string }[] }>("validate_recipe", { id }),
  blankRecipeDocument: () => invoke<RecipeDocument>("blank_recipe_document"),
  loadRecipeDocument: (id: string) => invoke<RecipeDocument>("load_recipe_document", { id }),
  validateRecipeDocument: (document: RecipeDocument) =>
    invoke<{ ok: boolean; issues: { level: string; message: string; field?: string; plain?: string }[] }>("validate_recipe_document", { document }),
  saveRecipeDocument: (document: RecipeDocument) => invoke<RecipeInfo>("save_recipe_document", { document }),
  draftRecipeFromDescription: (description: string, model?: string | null) =>
    invoke<RecipeDocument>("draft_recipe_from_description", { description, model: model ?? null }),
  duplicateRecipe: (id: string) => invoke<RecipeInfo>("duplicate_recipe", { id }),
  deleteUserRecipe: (id: string, deleteRuns = false) => invoke<void>("delete_user_recipe", { id, deleteRuns }),
  hideRecipe: (id: string) => invoke<string[]>("hide_recipe", { id }),
  unhideRecipe: (id: string) => invoke<string[]>("unhide_recipe", { id }),
  listHiddenRecipes: () => invoke<string[]>("list_hidden_recipes"),
  recipeRunCreatedFiles: (id: string) => invoke<string[]>("recipe_run_created_files", { id }),
  renameUserRecipe: (id: string, name: string) => invoke<RecipeInfo>("rename_user_recipe", { id, name }),
  userRecipeFolder: (id: string) => invoke<string>("user_recipe_folder", { id }),
  exportRecipe: (id: string, path: string) => invoke<{ formatVersion: number; recipeId: string; name: string; appVersion: string; createdAt: string }>("export_recipe", { id, path }),
  previewRecipeFile: (path: string) => invoke<RecipeSharePreview>("preview_recipe_file", { path }),
  importRecipeFile: (path: string, choice?: CollisionChoice | null) =>
    invoke<RecipeInfo>("import_recipe_file", { path, choice: choice ?? null }),
  stashRecipeFile: (name: string, bytes: number[]) => invoke<string>("stash_recipe_file", { name, bytes }),
  getRecipeGalleryHidden: () => invoke<boolean>("get_recipe_gallery_hidden"),
  setRecipeGalleryHidden: (hidden: boolean) => invoke<void>("set_recipe_gallery_hidden", { hidden }),
  fetchRecipeGallery: () => invoke<GalleryFetch>("fetch_recipe_gallery"),
  downloadRecipeGalleryEntry: (file: string, sha256: string) =>
    invoke<string>("download_recipe_gallery_entry", { file, sha256 }),
  takeOpenedRecipeFiles: () => invoke<string[]>("take_opened_recipe_files"),
  completeRecipeStage: (id: string) => invoke<RecipeRunView>("complete_recipe_stage", { id }),
  startRecipeRun: (recipeId: string, mode: "preview" | "full", params?: Record<string, unknown>, model?: string | null, workspace?: string | null) =>
    invoke<RecipeRunView>("start_recipe_run", { recipeId, mode, params: params ?? {}, model: model ?? null, workspace: workspace ?? null }),
  listRecipeRuns: (recipeId?: string) => invoke<RecipeRun[]>("list_recipe_runs", { recipeId: recipeId ?? null }),
  getRecipeRun: (id: string) => invoke<RecipeRunView>("get_recipe_run", { id }),
  recipeRunForChat: (conversationId: string) => invoke<RecipeRunView | null>("recipe_run_for_chat", { conversationId }),
  pauseRecipeRun: (id: string) => invoke<RecipeRun>("pause_recipe_run", { id }),
  resumeRecipeRun: (id: string) => invoke<RecipeRun>("resume_recipe_run", { id }),
  renameRecipeRun: (id: string, title: string) => invoke<RecipeRun>("rename_recipe_run", { id, title }),
  deleteRecipeRun: (id: string, trashFiles = false) => invoke<void>("delete_recipe_run", { id, trashFiles }),
  approveRecipeStage: (id: string) => invoke<RecipeRun>("approve_recipe_stage", { id }),
  approveRecipeEdit: (runId: string, index: number, text?: string) =>
    invoke<RecipeRunView>("approve_recipe_edit", { runId, index, text: text ?? null }),
  approveAllRecipeEdits: (runId: string) => invoke<RecipeRunView>("approve_all_recipe_edits", { runId }),
  rejectRecipeEdit: (runId: string, index: number) => invoke<RecipeRunView>("reject_recipe_edit", { runId, index }),
  restoreRecipeRevision: (runId: string, revisionId: string) =>
    invoke<RecipeRunView>("restore_recipe_revision", { runId, revisionId }),
  exportRecipePoem: (runId: string, format: "sms" | "card", title?: string) =>
    invoke<string>("export_recipe_poem", { runId, format, title: title ?? null }),
  analyzeMeterLines: (lines: string[], form?: string) => invoke<MeterReport>("analyze_meter_lines", { lines, form: form ?? null }),
  previewImport: (path: string) => invoke<ImportPreview>("preview_import", { path }),
  runImport: (path: string, options: ImportOptions, onProgress: (p: ImportProgress) => void) => {
    const channel = new Channel<ImportProgress>();
    channel.onmessage = onProgress;
    return invoke<ImportSummary>("run_import", { path, options, onProgress: channel });
  },
  dataState: () => invoke<DataState>("data_state"),
  backupSave: (path: string, kept: Record<string, string>, onProgress: (p: BackupProgress) => void) => {
    const channel = new Channel<BackupProgress>();
    channel.onmessage = onProgress;
    return invoke<BackupSummary>("backup_save", { path, interface: kept, onProgress: channel });
  },
  backupCheck: (path: string, onProgress: (p: BackupProgress) => void) => {
    const channel = new Channel<BackupProgress>();
    channel.onmessage = onProgress;
    return invoke<BackupSummary>("backup_check", { path, onProgress: channel });
  },
  backupCancel: () => invoke<void>("backup_cancel"),
  /** Closes the app when it is done. */
  backupRestore: (path: string, kept: Record<string, string>, onProgress: (p: BackupProgress) => void) => {
    const channel = new Channel<BackupProgress>();
    channel.onmessage = onProgress;
    return invoke<void>("backup_restore", { path, interface: kept, onProgress: channel });
  },
  /** Closes the app when it is done. */
  startFresh: (keepModels: boolean, kept: Record<string, string>) => invoke<void>("start_fresh", { keepModels, interface: kept }),
  /** Closes the app when it is done. */
  bringBackData: (id: string, kept: Record<string, string>) => invoke<void>("bring_back_data", { id, interface: kept }),
  forgetData: (id: string) => invoke<void>("forget_data", { id }),
  dataInterface: () => invoke<Record<string, string> | null>("data_interface"),
  dataInterfaceDone: () => invoke<void>("data_interface_done"),
  dataReport: () => invoke<DataReport | null>("data_report"),
  dataReportSeen: () => invoke<void>("data_report_seen"),
};

export function formatBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)} MB`;
  return `${n} B`;
}
