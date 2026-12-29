import type { BackendConfig, CloudModel, CloudStatus, ModelEntry } from "../api";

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
    pastChats: false,
    offer: true,
  },
  spent: 1.17,
  keyPage: "https://openrouter.ai/keys/0",
};

/** The account as the list of servers has it. */
export const CLOUD_SERVER: BackendConfig = {
  id: "openrouter",
  name: "OpenRouter",
  kind: "openai",
  baseUrl: "https://openrouter.ai/api/v1",
  apiKey: null,
  enabled: true,
  builtin: false,
  hosted: CLOUD_CONNECTED.settings!,
};

/** More models from the provider, to choose from. */
export const CLOUD_CATALOG: CloudModel[] = [
  ...CLOUD_SERVER.hosted!.models,
  { id: "example/large", name: "Example Large", context: 1_000_000, vision: true, prompt: 3, completion: 15 },
  { id: "example/coder", name: "Example Coder", context: 256_000, vision: false, prompt: 0.3, completion: 1.2 },
  { id: "example/open-free", name: "Example Open", context: 128_000, vision: false, prompt: 0, completion: 0 },
];

/** Those in the person's lists, beside the models on this Mac. */
export const CLOUD_ENTRIES = CLOUD_SERVER.hosted!.models.map(
  (m) =>
    ({
      key: `openrouter::${m.id}`,
      name: m.id,
      backendId: "openrouter",
      backendName: "OpenRouter",
      size: 0,
      parameterSize: null,
      quantization: null,
      loaded: false,
      sizeVram: null,
      expiresAt: null,
      fit: null,
      family: null,
      capabilities: { chat: true, vision: m.vision, tools: true, embeddings: false },
      place: "cloud",
      away: "server",
      unattended: false,
      price: { prompt: m.prompt, completion: m.completion },
    }) as ModelEntry,
);
