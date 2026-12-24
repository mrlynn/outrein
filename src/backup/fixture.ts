import type { BackupSummary, DataReport, DataState } from "./types";

const counts = { chats: 128, messages: 2140, projects: 6, memories: 23, assistants: 4 };
const models = [
  { key: "engine::Qwen3-8B", name: "Qwen3 8B", source: "Built-in", bytes: 5_030_000_000 },
  { key: "ollama::llama3.2:3b", name: "llama3.2:3b", source: "Ollama", bytes: 2_020_000_000 },
];

export const SUMMARY: BackupSummary = {
  path: "/Users/sam/Documents/Outrein Backup 2026-12-24.outreinbackup",
  bytes: 48_200_000,
  createdAt: "2026-12-24T09:12:00Z",
  appVersion: "0.6.0",
  counts,
  files: 312,
  models,
  keys: ["Web search", "Tickets"],
  unsavedWork: ["breakout-high-scores"],
  skipped: [],
};

export const STATE: DataState = {
  reopens: true,
  backup: { path: SUMMARY.path, at: SUMMARY.createdAt, problem: "" },
  asides: [{ id: "6f0c", at: "2026-12-23T18:40:00Z", why: "fresh", counts, bytes: 7_400_000_000, unsavedWork: [] }],
};

export const REPORT: DataReport = {
  what: "restored",
  message: "",
  counts,
  createdAt: SUMMARY.createdAt,
  models,
  keys: ["Tickets"],
  missingFolders: ["/Users/sam/code/breakout"],
};
