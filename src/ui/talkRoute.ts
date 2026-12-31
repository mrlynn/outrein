/**
 * Cheap routing for a spoken turn. The big model is never asked. A later
 * step may ask the small voice model when this returns "unsure".
 */

export type TalkRoute = "chat" | "work" | "stop" | "also" | "unsure";

const STOP = /\b(stop|cancel|never mind|nevermind|hold on|that's enough|thats enough|forget it)\b/i;
const ALSO = /\b(also|and also|as well|plus|too)\b/i;
const WORK =
  /\b(file|files|folder|directory|code|coding|test|tests|bug|git|commit|diff|search|look up|lookup|research|calendar|email|remind|write|edit|create|make|run|execute|shell|terminal|read|open|list|compile|build|deploy|debug|implement|refactor|fix|patch|review|summarise|summarize|download|install|schedule|meeting notes)\b/i;
const LONG = /\b(step by step|in detail|explain how|analyse|analyze|prove|walk me through)\b/i;
const CHAT =
  /^(hi|hello|hey|thanks|thank you|good (morning|afternoon|evening)|how are you|who are you|what's up|whats up|yo)\b/i;

/** What a spoken sentence is asking for, without a model. */
export function routeSpoken(text: string): TalkRoute {
  const said = text.trim();
  if (!said) return "chat";
  if (STOP.test(said) && said.split(/\s+/).length <= 8) return "stop";
  if (ALSO.test(said) && (WORK.test(said) || LONG.test(said))) return "also";
  if (WORK.test(said) || LONG.test(said)) return "work";
  if (CHAT.test(said) || said.split(/\s+/).length <= 6) return "chat";
  return "unsure";
}

/** Reads a JSON decision from the small model. Anything odd is treated as work. */
export function routeFromModel(raw: string): TalkRoute {
  const match = raw.match(/\{[\s\S]*\}/);
  if (!match) return "work";
  try {
    const value = JSON.parse(match[0]) as { route?: string };
    if (value.route === "chat" || value.route === "work" || value.route === "stop" || value.route === "also") return value.route;
  } catch {
    /* The small model sometimes wraps the JSON in a sentence. */
  }
  return "work";
}

export const CANNED_ACKS = ["On it.", "Sure, working on it.", "Give me a moment."] as const;
export const CANNED_ACK = CANNED_ACKS[0];
export const CANNED_STOP = "Stopped.";
export const CANNED_QUEUE = "I'll do that next.";
export const CANNED_CHAT = "I'm here.";

let ackAt = 0;

/** The next short acknowledgement, so the same line is not said every time. */
export function nextAck(): string {
  const line = CANNED_ACKS[ackAt % CANNED_ACKS.length];
  ackAt += 1;
  return line;
}

/** Tests start from the first acknowledgement. */
export function resetAcks() {
  ackAt = 0;
}
