import type { UsageSharingView } from "./types";
import type { UsageIo } from "./UsageSharing";

/** Sharing as the preview shows it: asked, not answered yet. */
const VIEW: UsageSharingView = {
  enabled: false,
  sends: true,
  ask: true,
  next: {
    format: 1,
    install: "a random number, made when you turn this on",
    day: "2026-12-26",
    app: "0.6.0",
    macos: "26",
    chip: "Apple M4 Pro",
    memoryGb: 48,
    chats: 4,
    messages: 31,
    tokens: 18_240,
    toolErrors: 1,
    tools: { files: 22, shell: 6, web: 2 },
    features: { assistants: 5, goals: 1, sleep: 1 },
    servers: { "built-in": 12, ollama: 19 },
    models: [
      { name: "qwen3.5 9b", steps: 19, tokensPerSecond: 46 },
      { name: "gemma4 12b", steps: 12, tokensPerSecond: 38 },
    ],
  },
  last: null,
  canForget: false,
  forgetting: false,
};

let view = VIEW;
export const USAGE_IO: UsageIo = {
  getUsageSharing: async () => view,
  setUsageSharing: async (on) => (view = { ...view, enabled: on, ask: false, canForget: view.canForget || on }),
  forgetUsage: async () => (view = { ...VIEW, ask: false }),
};
