import type { Attachment, MentionHit, Message } from "./api";
import { ASSISTANTS } from "./assistants-fixture";
import { SAMPLE_RECIPES } from "./recipes/fixture";
import type { MentionSource } from "./ui/mentions";

const FILES = [
  "README.md",
  "package.json",
  "src/api.ts",
  "src/App.tsx",
  "src/ui/apiErrors.ts",
  "src/components/Composer.tsx",
  "src/components/MessageBubble.tsx",
  "docs/api design.md",
];
const FOLDERS = ["src/", "docs/", "src/components/", "src/ui/"];
const last = (path: string) => path.replace(/\/$/, "").split("/").pop()!;

const text = (name: string, body: string, more: Partial<Attachment> = {}): Attachment => ({ name, kind: "text", size: body.length, text: body, ...more });

/** What the app would read for a mention in the made-up project. */
export async function readFixture(kind: "path" | "project" | "recipe", id: string): Promise<Attachment> {
  if (kind === "recipe") {
    const recipe = SAMPLE_RECIPES.find((r) => r.id === id);
    if (!recipe) throw new Error("No such recipe.");
    return text(recipe.name, `${recipe.summary}\n`.repeat(24), { kind: "recipe", mention: `@${recipe.name}` });
  }
  if (kind === "project") return text(id, "Ship in March.\n", { mention: `@${id}` });
  if (FOLDERS.includes(id)) return text(last(id), "Composer.tsx\nMessageBubble.tsx\n", { kind: "folder", mention: `@${id}`, path: id });
  if (!FILES.includes(id)) throw new Error(`There is no \`${id}\` in this chat's folders.`);
  return text(last(id), "export async function load() {}\n".repeat(120), { mention: `@${id}`, path: id });
}

/** `@` over a made-up project, for previews and tests. */
export const MENTIONS: MentionSource = {
  assistants: ASSISTANTS,
  currentId: null,
  recipes: SAMPLE_RECIPES,
  projectFiles: [text("roadmap.md", "Ship in March.\n")],
  chatFiles: [text("notes.pdf", "Notes", { kind: "pdf", pages: 3 })],
  search: async (query) => {
    const q = query.toLowerCase();
    const hit = (kind: MentionHit["kind"]) => (path: string): MentionHit => ({ kind, name: last(path), path });
    const fits = (path: string) => path.toLowerCase().includes(q);
    return [...FILES.filter(fits).map(hit("file")), ...FOLDERS.filter(fits).map(hit("folder"))];
  },
  read: readFixture,
};

export const MENTION_DRAFT = "@Rook does @src/api.ts retry when a request fails? See how @src/components/ calls it.";

const say = (id: string, role: Message["role"], content: string, more: Partial<Message> = {}): Message => ({
  id,
  conversationId: "pc1",
  role,
  content,
  model: role === "assistant" ? "ollama::qwen3:8b" : null,
  createdAt: "2026-12-24T09:00:00Z",
  toolCalls: null,
  toolCallId: null,
  toolName: null,
  toolOk: null,
  ...more,
});

/** Pip's chat, with one message handed to Rook. */
export const mentionChat = async (): Promise<Message[]> => [
  say("mt1", "user", "What does this project use to talk to the server?"),
  say("mt2", "assistant", "One file does all of it: `src/api.ts`. Every screen goes through its `load` function."),
  say("mt3", "user", "@Rook does @src/api.ts handle a request that fails?", { attachments: [await readFixture("path", "src/api.ts")] }),
  say("mt4", "assistant", "It doesn't. `load` has no `catch`, so a failed request reaches the screen as an error nobody handles. That is the one to fix first.", {
    speaker: { id: "rook", name: "Rook" },
  }),
];
