import type { CloudStatus } from "../api";

/** Example cloud accounts for previews and tests. The prices are made up. */
export const CLOUD_OFF: CloudStatus = {
  provider: "openrouter",
  name: "OpenRouter",
  settings: null,
  spent: null,
  keyLimit: null,
  keyLeft: null,
  keyPage: null,
  problem: null,
};

export const CLOUD_CONNECTED: CloudStatus = {
  ...CLOUD_OFF,
  settings: {
    provider: "openrouter",
    limit: 5,
    models: [
      { id: "z-ai/glm-5.3-flash", name: "GLM 5.3 Flash", context: 200_000, vision: false, prompt: 0.075, completion: 0.4 },
      { id: "z-ai/glm-5.3", name: "GLM 5.3", context: 200_000, vision: false, prompt: 0.6, completion: 2.2 },
    ],
    memories: false,
    offer: true,
  },
  spent: 1.17,
  keyPage: "https://openrouter.ai/keys/0",
};
