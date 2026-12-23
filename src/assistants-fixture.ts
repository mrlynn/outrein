import type { Message, Profile } from "./api";

const READS = ["list_dir", "glob", "grep", "search_code", "read_file"];
const made = (id: string, name: string, look: string, tagline: string, greeting: string, more: string[] = []): Profile => ({
  id,
  name,
  look,
  tagline,
  greeting,
  icon: null,
  systemPrompt: "",
  model: null,
  fastModel: null,
  heavyModel: null,
  verifyCommand: null,
  verifyMaxRetries: null,
  reviewEdits: false,
  planFirst: false,
  useTools: true,
  allowedTools: [...READS, ...more],
});

/** The starters in `profiles.rs`, for previews and tests. */
export const ASSISTANTS: Profile[] = [
  made("rook", "Rook", "lens", "Reads code and looks for what breaks", "What should I look at?", ["git_status", "git_diff", "git_log"]),
  made("scout", "Scout", "glasses", "Looks things up and shows the source", "What do you want to find out?", ["web_search", "fetch_url"]),
  made("wren", "Wren", "reader", "Edits your writing and keeps your voice", "What are we writing?"),
];

const say = (id: string, role: Message["role"], content: string, speaker?: Message["speaker"]): Message => ({
  id,
  conversationId: "pc1",
  role,
  content,
  model: role === "assistant" ? "ollama::qwen3:8b" : null,
  createdAt: "2026-12-23T18:00:00Z",
  toolCalls: null,
  toolCallId: null,
  toolName: null,
  toolOk: null,
  speaker,
});

/** A chat that Pip started and Wren took over. */
export const LETTER_CHAT: Message[] = [
  say("lt1", "user", "We can't renew the hall for spring. Write a short note to the board."),
  say(
    "lt2",
    "assistant",
    "I am writing to let you know that we will not be able to renew the hall for spring. As I have said before, the cost has gone up twice this year. We should look for another place before March.",
  ),
  say("lt3", "user", "Can you make it shorter? I don't want to sound annoyed."),
  say(
    "lt4",
    "assistant",
    "> We can't renew the hall for spring. The cost has gone up twice this year, so we should find another place before March.\n\nThe only line that sounded annoyed was “as I have said before,” so I took it out. The rest just gets to the point sooner.",
    { id: "wren", name: "Wren" },
  ),
];
