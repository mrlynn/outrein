import { Channel, invoke } from "@tauri-apps/api/core";

/** How an Ollama model's size compares with the configured VRAM budget. */
export type VramFit = "fits" | "tight" | "spill";

export interface ModelEntry {
  /** `backend::model`: what conversations store and the backend resolves. */
  key: string;
  name: string;
  backendId: string;
  backendName: string;
  size: number;
  parameterSize: string | null;
  /** True when Ollama reports this model loaded in memory. */
  loaded: boolean;
  sizeVram: number | null;
  expiresAt: string | null;
  /** Null for non-Ollama models and when no VRAM budget is known. */
  fit: VramFit | null;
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
  unreachable: { backendName: string; error: string }[];
}

export interface BackendConfig {
  id: string;
  name: string;
  kind: "ollama" | "openai";
  baseUrl: string;
  apiKey: string | null;
  enabled: boolean;
  builtin: boolean;
}

export type ToolMode = "auto" | "native" | "prompt";

export interface ModelPrefs {
  numCtx: number;
  temperature: number | null;
  /** null leaves thinking up to the model. */
  think: boolean | null;
}

export interface ContextUsage {
  used: number;
  window: number;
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
  useTools: boolean;
  /** null allows every tool; `server__*` allows all of an MCP server's tools. */
  allowedTools: string[] | null;
}

/** Keys saved before multiple backends existed are plain Ollama model names. */
export function normalizeModelKey(key: string): string {
  return key.includes("::") ? key : `ollama::${key}`;
}

export function modelName(key: string): string {
  const i = key.indexOf("::");
  return i >= 0 ? key.slice(i + 2) : key;
}

export interface Conversation {
  id: string;
  title: string;
  model: string | null;
  workspace: string | null;
  profileId: string | null;
  compareGroup: string | null;
  createdAt: string;
  updatedAt: string;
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

export type Decision = "approve" | "alwaysAllow" | "deny";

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
}

export type ChatEvent =
  | { event: "started"; data: { userMessage: Message } }
  | { event: "delta"; data: { text: string } }
  | { event: "thinkDelta"; data: { text: string } }
  | { event: "context"; data: ContextUsage }
  | { event: "step"; data: { model: string; route: string; reason: string } }
  | { event: "assistant"; data: { message: Message } }
  | { event: "approvalNeeded"; data: { callId: string } }
  | { event: "toolResult"; data: { message: Message } }
  | { event: "notice"; data: { text: string } }
  | { event: "finished"; data: { tokensPerSecond: number | null; cancelled: boolean } };

export interface TurnEdit {
  messageId: string;
  files: string[];
  reverted: boolean;
}

export interface RevertReport {
  restored: string[];
  removed: string[];
  skipped: string[];
  summary: string;
}

export const api = {
  listModels: () => invoke<ModelList>("list_models"),
  getRuntimeSettings: () => invoke<RuntimeSettings>("get_runtime_settings"),
  setRuntimeSettings: (
    vramBudget: string,
    keepAlive: string,
    embeddingModel: string,
    shellSandbox: boolean,
  ) =>
    invoke<RuntimeSettings>("set_runtime_settings", {
      vramBudget,
      keepAlive,
      embeddingModel,
      shellSandbox,
    }),
  setShellSandbox: (enabled: boolean) =>
    invoke<RuntimeSettings>("set_shell_sandbox", { enabled }),
  listEmbeddingModels: () => invoke<string[]>("list_embedding_models"),
  indexStatus: (workspace: string) => invoke<IndexStatus>("index_status", { workspace }),
  indexWorkspace: (workspace: string) => invoke<IndexStatus>("index_workspace", { workspace }),
  setActiveWorkspace: (workspace: string | null) =>
    invoke<void>("set_active_workspace", { workspace }),
  listBackends: () => invoke<BackendConfig[]>("list_backends"),
  saveBackends: (backends: BackendConfig[]) => invoke<void>("save_backends", { backends }),
  listProfiles: () => invoke<Profile[]>("list_profiles"),
  saveProfile: (profile: Profile) => invoke<Profile>("save_profile", { profile }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  setConversationProfile: (id: string, profileId: string | null) =>
    invoke<void>("set_conversation_profile", { id, profileId }),
  getToolMode: (model: string) => invoke<ToolMode>("get_tool_mode", { model }),
  setToolMode: (model: string, mode: ToolMode) => invoke<void>("set_tool_mode", { model, mode }),
  getModelPrefs: (model: string) => invoke<ModelPrefs>("get_model_prefs", { model }),
  setModelPref: (model: string, pref: "numCtx" | "temperature" | "think", value: string | null) =>
    invoke<ModelPrefs>("set_model_pref", { model, pref, value }),
  listConversations: () => invoke<Conversation[]>("list_conversations"),
  createConversation: (model: string | null, workspace: string | null) =>
    invoke<Conversation>("create_conversation", { model, workspace }),
  createComparison: (models: string[], workspace: string | null, profileId: string | null) =>
    invoke<Conversation[]>("create_comparison", { models, workspace, profileId }),
  setWorkspace: (id: string, workspace: string | null) =>
    invoke<void>("set_workspace", { id, workspace }),
  listTurnEdits: (conversationId: string) =>
    invoke<TurnEdit[]>("list_turn_edits", { conversationId }),
  revertTurn: (conversationId: string, messageId: string) =>
    invoke<RevertReport>("revert_turn", { conversationId, messageId }),
  respondToolCall: (callId: string, decision: Decision) =>
    invoke<void>("respond_tool_call", { callId, decision }),
  listToolSettings: () => invoke<ToolSetting[]>("list_tool_settings"),
  setToolPermission: (name: string, permission: Permission) =>
    invoke<void>("set_tool_permission", { name, permission }),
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
  listMessages: (conversationId: string) =>
    invoke<Message[]>("list_messages", { conversationId }),
  cancelGeneration: (conversationId: string) =>
    invoke<void>("cancel_generation", { conversationId }),
  sendMessage: (
    conversationId: string,
    model: string,
    content: string,
    useTools: boolean,
    onEvent: (e: ChatEvent) => void,
  ) => {
    const channel = new Channel<ChatEvent>();
    channel.onmessage = onEvent;
    return invoke<void>("send_message", {
      conversationId,
      model,
      content,
      useTools,
      onEvent: channel,
    });
  },
};

export function formatBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)} MB`;
  return `${n} B`;
}
