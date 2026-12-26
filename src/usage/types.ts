/** One day's report, exactly as it is sent. Made in src-tauri/src/telemetry.rs. */
export interface UsageReport {
  format: number;
  install: string;
  day: string;
  app: string;
  macos: string;
  chip: string;
  memoryGb: number;
  chats: number;
  messages: number;
  tokens: number;
  toolErrors: number;
  tools: Record<string, number>;
  features: Record<string, number>;
  servers: Record<string, number>;
  models: { name: string; steps: number; tokensPerSecond?: number }[];
}

export interface UsageSharingView {
  enabled: boolean;
  /** False in a development build, which never sends. */
  sends: boolean;
  /** Home may ask, once. */
  ask: boolean;
  /** Today's report as it stands, whether or not sharing is on. */
  next: UsageReport;
  last: { at: string; report: UsageReport } | null;
  canForget: boolean;
  /** Asked to delete, and the site hasn't confirmed it yet. */
  forgetting: boolean;
}
