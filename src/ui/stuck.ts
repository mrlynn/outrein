import type { ModelEntry, StuckKind } from "../api";

/** Sent by the recovery buttons. They read as the person's own words in the chat. */
export const SMALLER_STEPS_PROMPT =
  "Let's break this into smaller steps. List what is left as a few small steps, do only the first one, then stop and tell me how it went.";

export const STRONGER_PROMPT =
  "Pick this up from where it stopped. Use the summary above, don't repeat what already failed, and finish what is left.";

/** Sent when a bigger model takes over a turn that finished, but may have fallen short. */
export const HANDOFF_PROMPT =
  "Look over the last answer against what I asked. Fix or finish whatever falls short, and say what you changed.";

/** Starts a hint in the composer, for the person to finish. */
export function hintDraft(kind: StuckKind): string {
  switch (kind) {
    case "repeat":
    case "similar":
    case "circle":
      return "Try again, but don't repeat what you just did. Hint: ";
    case "failing":
      return "Try again without the tool that kept failing. Hint: ";
    case "malformed":
      return "Try again with one simple tool call at a time. Hint: ";
    case "runaway":
      return "Try again and keep each reply short. Hint: ";
    default: {
      const unexpected: never = kind;
      return unexpected;
    }
  }
}

/**
 * Installed chat models bigger than the current one that this Mac has room
 * for, the next size up first. Size on disk stands in for strength.
 */
export function strongerModels(models: ModelEntry[], currentKey: string): ModelEntry[] {
  const current = models.find((m) => m.key === currentKey);
  if (!current || !current.size) return [];
  return models
    .filter((m) => m.key !== currentKey && m.size > current.size * 1.2 && m.fit !== "spill" && m.capabilities?.embeddings !== true)
    .sort((a, b) => a.size - b.size);
}
