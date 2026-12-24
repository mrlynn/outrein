import type { AutoPick, Message, ModelEntry } from "../api";

/** Example picks for previews and tests; the wording matches `auto.rs`. */
const NINE = { key: "engine::Qwen3.5-9B", name: "Qwen3.5-9B" };
const BIG = { key: "ollama::qwen4:latest", name: "qwen4:latest" };
const SEER = { key: "ollama::gemma4:12b", name: "gemma4:12b" };

const ruledOut = (m: typeof NINE, out: string, loaded = false) => ({
  ...m,
  loaded,
  tested: true,
  out,
  waitSeconds: null,
  workSeconds: null,
  chance: null,
  totalSeconds: null,
});

export const AUTO_FIRST: AutoPick = {
  messageId: "u1",
  model: BIG.key,
  name: BIG.name,
  fromName: null,
  reason: "loaded",
  text: "qwen4:latest is already loaded, and no other model would save enough time to be worth loading.",
  loadSeconds: null,
  care: "balanced",
  considered: [
    { ...BIG, loaded: true, tested: true, out: null, waitSeconds: 4, workSeconds: 18, chance: 0.82, totalSeconds: 33 },
    { ...NINE, loaded: false, tested: true, out: null, waitSeconds: 9, workSeconds: 26, chance: 0.68, totalSeconds: 54 },
    { ...SEER, loaded: false, tested: false, out: null, waitSeconds: 11, workSeconds: 33, chance: 0.61, totalSeconds: 67 },
  ],
};

export const AUTO_SEES: AutoPick = {
  messageId: "u2",
  model: SEER.key,
  name: SEER.name,
  fromName: BIG.name,
  reason: "sees",
  text: "This message has a picture, and qwen4:latest can't see pictures. It hasn't been tested on real jobs here, so this is partly a guess from its size.",
  loadSeconds: 7,
  care: "balanced",
  considered: [
    { ...SEER, loaded: false, tested: false, out: null, waitSeconds: 14, workSeconds: 33, chance: 0.61, totalSeconds: 70 },
    ruledOut(NINE, "Can't see pictures"),
    ruledOut(BIG, "Can't see pictures", true),
  ],
};

export const AUTO_LOADING: AutoPick = { ...AUTO_FIRST, reason: "soonest", text: "Nothing was loaded, and qwen4:latest should get to a good answer soonest.", loadSeconds: 24 };

const said = (id: string, role: "user" | "assistant", content: string, model: string | null = null): Message => ({
  id,
  conversationId: "c",
  role,
  content,
  model,
  createdAt: "2026-12-24T15:00:00Z",
  toolCalls: null,
  toolCallId: null,
  toolName: null,
  toolOk: null,
});

export const AUTO_MESSAGES: Message[] = [
  said("u1", "user", "Draw up a plan for a 2 by 3 metre vegetable bed that gets sun until two."),
  said("a1", "assistant", "Put the tall crops along the north edge so they don't shade the rest: beans on canes, then tomatoes. Lettuce, spinach and radishes do well in front, since they like the shade that comes after two.", BIG.key),
  said("u2", "user", "Here's a photo of the spot. Does anything change?"),
  said("a2", "assistant", "Yes. The fence is on the west side, so the back left corner loses the sun first. Move the tomatoes to the right and put the lettuce in that corner.", SEER.key),
];

const model = (m: typeof NINE, backendName: string, parameterSize: string, size: number, loaded = false): ModelEntry => ({
  ...m,
  backendId: m.key.split("::")[0],
  backendName,
  size,
  parameterSize,
  quantization: null,
  loaded,
  sizeVram: null,
  expiresAt: null,
  family: null,
  fit: "fits",
});

export const AUTO_MODELS: ModelEntry[] = [
  model(NINE, "Built-in", "9B", 5_700_000_000),
  model(BIG, "Ollama", "35B", 26_000_000_000, true),
  model(SEER, "Ollama", "12B", 8_100_000_000),
];
