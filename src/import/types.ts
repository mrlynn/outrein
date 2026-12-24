export type ImportSource = "chatgpt" | "claude";

export interface ChatPreview {
  id: string;
  title: string;
  updatedAt?: string | null;
}

export interface ImportPreview {
  source: ImportSource;
  sourceLabel: string;
  chats: number;
  projects: number;
  messages: number;
  skipped: number;
  earliest?: string | null;
  latest?: string | null;
  problems: string[];
  titles: ChatPreview[];
}

export interface ImportOptions {
  dryRun?: boolean;
  from?: string | null;
  to?: string | null;
  query?: string | null;
  projectId?: string | null;
  makeFolder?: boolean;
  learn?: boolean;
}

export interface ImportProgress {
  done: number;
  total: number;
  title: string;
}

export interface ImportSummary {
  source: ImportSource;
  sourceLabel: string;
  dryRun: boolean;
  chats: number;
  imported: number;
  already: number;
  skipped: number;
  projects: number;
  projectsImported: number;
  messages: number;
  problems: string[];
  conversationIds: string[];
  summary: string;
}

export function sourceMark(source?: string | null): string | undefined {
  if (source === "chatgpt") return "From ChatGPT";
  if (source === "claude") return "From Claude";
  return undefined;
}

export function formatRange(earliest?: string | null, latest?: string | null): string {
  const a = earliest?.slice(0, 10);
  const b = latest?.slice(0, 10);
  if (a && b && a !== b) return `${a} – ${b}`;
  return a || b || "Dates unknown";
}
