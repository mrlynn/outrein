import type { Choices, Who } from "./link";

export const PIP: Who = { assistant: null, model: null };
const KEY = "outrein.who";

interface Saved { who: Who; choices: Choices | null }

/** Who the person picked for new chats, and who there was to pick from. */
export function savedWho(): Saved {
  try {
    const old = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (old?.who) return { who: old.who, choices: old.choices ?? null };
  } catch {
    // Someone else's, or cut short.
  }
  return { who: PIP, choices: null };
}

export const saveWho = (saved: Saved) => localStorage.setItem(KEY, JSON.stringify(saved));

/** What was picked, as far as the Mac still has it. */
export function still(who: Who, { assistants, models }: Choices): Who {
  return {
    assistant: assistants.find((a) => a.id === who.assistant?.id) ?? null,
    model: models.find((m) => m.key === who.model?.key) ?? null,
  };
}
