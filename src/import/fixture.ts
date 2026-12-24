import type { ImportPreview, ImportSummary } from "./types";

export const PREVIEW_CHATGPT: ImportPreview = {
  source: "chatgpt",
  sourceLabel: "ChatGPT",
  chats: 18,
  projects: 0,
  messages: 246,
  skipped: 1,
  earliest: "2023-04-12T09:00:00Z",
  latest: "2024-11-02T18:30:00Z",
  problems: ["Broken mapping: mapping is missing or not a tree"],
  titles: [
    { id: "chat-garden-1", title: "Watering the tomato bed", updatedAt: "2024-03-09T12:00:00Z" },
    { id: "chat-photo-1", title: "A photo of the seedlings", updatedAt: "2024-03-10T12:00:00Z" },
    { id: "chat-missing-1", title: "Imported chat", updatedAt: "2024-03-11T12:00:00Z" },
  ],
};

export const SUMMARY_CHATGPT: ImportSummary = {
  source: "chatgpt",
  sourceLabel: "ChatGPT",
  dryRun: false,
  chats: 18,
  imported: 17,
  already: 0,
  skipped: 1,
  projects: 0,
  projectsImported: 1,
  messages: 240,
  problems: ["Broken mapping: mapping is missing or not a tree"],
  conversationIds: ["imported-1"],
  summary: "Imported 17 chats from ChatGPT (0 already here, 1 skipped).",
};
