/** What backup/mod.rs and backup/switch.rs send. */

export interface DataCounts {
  chats: number;
  messages: number;
  projects: number;
  memories: number;
  assistants: number;
}

export interface ModelNote {
  key: string;
  name: string;
  source: string;
  bytes: number;
}

export interface BackupSummary {
  path: string;
  bytes: number;
  createdAt: string;
  appVersion: string;
  counts: DataCounts;
  files: number;
  models: ModelNote[];
  /** What had a key that was left out. */
  keys: string[];
  unsavedWork: string[];
  skipped: string[];
}

export interface BackupProgress {
  phase: "copying" | "checking" | "restoring";
  done: number;
  total: number;
}

/** Data that made way for other data, and can come back. */
export interface Aside {
  id: string;
  at: string;
  why: "restore" | "fresh" | "back";
  counts: DataCounts;
  bytes: number;
  unsavedWork: string[];
}

export interface DataState {
  /** False in a development build, which only quits. */
  reopens: boolean;
  /** The last checked backup. `problem` is empty while it still holds everything. */
  backup: { path: string; at: string; problem: string } | null;
  asides: Aside[];
}

export interface DataReport {
  what: "restored" | "back" | "failed";
  message: string;
  counts: DataCounts;
  createdAt: string | null;
  models: ModelNote[];
  keys: string[];
  missingFolders: string[];
}

export type DataFlow = "save" | "restore" | "fresh";

const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** "120 chats, 4 projects and 12 memories". */
export function describeCounts(c: DataCounts): string {
  const parts = [
    c.chats && plural(c.chats, "chat"),
    c.projects && plural(c.projects, "project"),
    c.memories && plural(c.memories, "memory", "memories"),
  ].filter((p): p is string => !!p);
  if (!parts.length) return "No chats yet";
  return parts.length === 1 ? parts[0] : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}

export function day(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleString("en-US", { month: "long", day: "numeric", hour: "numeric", minute: "2-digit" });
}

/** "Outrein Backup 2026-12-24.outreinbackup" */
export function backupName(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `Outrein Backup ${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}.outreinbackup`;
}
