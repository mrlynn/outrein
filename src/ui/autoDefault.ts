import type { ModelEntry } from "../api";

/** What the person last chose for new chats: Auto ("true"), a model ("false"), or nothing yet. */
const AUTO_KEY = "outrein.autoModel";

/** Installed models Auto could pick for a chat: they hold a conversation, fit this Mac and keep the chat on it. */
export function chatModels(models: ModelEntry[]): ModelEntry[] {
  return models.filter(
    (m) => !m.away && m.capabilities?.embeddings !== true && m.capabilities?.chat !== false && !/embed/i.test(m.name) && m.fit !== "spill",
  );
}

/** Whether there is anything to choose between. */
export const hasChoice = (models: ModelEntry[]) => chatModels(models).length > 1;

/** Whether a new chat starts on Auto: as the person chose, or by itself once there are models to choose from. */
export function startsOnAuto(models: ModelEntry[]): boolean {
  const chosen = localStorage.getItem(AUTO_KEY);
  return chosen === null ? hasChoice(models) : chosen === "true";
}

/** Keeps a choice for new chats. Taking the only model there is says nothing about Auto. */
export function rememberAuto(on: boolean, models: ModelEntry[]) {
  if (on || hasChoice(models)) localStorage.setItem(AUTO_KEY, String(on));
}
