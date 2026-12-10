import { Channel, invoke } from "@tauri-apps/api/core";

export interface ModelInfo {
  name: string;
  size: number;
  parameterSize: string | null;
  family: string | null;
}

export interface Conversation {
  id: string;
  title: string;
  model: string | null;
  workspace: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface ToolCall {
  id: string;
  name: string;
  arguments: Record<string, unknown>;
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
}

export type ChatEvent =
  | { event: "started"; data: { userMessage: Message } }
  | { event: "delta"; data: { text: string } }
  | { event: "assistant"; data: { message: Message } }
  | { event: "approvalNeeded"; data: { callId: string } }
  | { event: "toolResult"; data: { message: Message } }
  | { event: "notice"; data: { text: string } }
  | { event: "finished"; data: { tokensPerSecond: number | null; cancelled: boolean } };

export const api = {
  listModels: () => invoke<ModelInfo[]>("list_models"),
  getOllamaUrl: () => invoke<string>("get_ollama_url"),
  setOllamaUrl: (url: string) => invoke<void>("set_ollama_url", { url }),
  listConversations: () => invoke<Conversation[]>("list_conversations"),
  createConversation: (model: string | null, workspace: string | null) =>
    invoke<Conversation>("create_conversation", { model, workspace }),
  setWorkspace: (id: string, workspace: string | null) =>
    invoke<void>("set_workspace", { id, workspace }),
  respondToolCall: (callId: string, decision: Decision) =>
    invoke<void>("respond_tool_call", { callId, decision }),
  listToolSettings: () => invoke<ToolSetting[]>("list_tool_settings"),
  setToolPermission: (name: string, permission: Permission) =>
    invoke<void>("set_tool_permission", { name, permission }),
  listMcpServers: () => invoke<McpServer[]>("list_mcp_servers"),
  addMcpServer: (name: string, commandLine: string, env: Record<string, string>) =>
    invoke<void>("add_mcp_server", { name, commandLine, env }),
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
