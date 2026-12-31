/**
 * After a cut-in, with no microphone in it: what of Pip's reply to keep, and
 * what to do when the interrupting turn has no usable words.
 */

export const SORRY = "Sorry, go ahead.";
export const INTERRUPTED = "(Interrupted.)";

/** The sentences that had started, marked so the next turn knows. */
export function spokenReply(said: string[], at: number | null): string {
  // `at` is the sentence being said. Between sentences it is null, and every
  // sentence already queued has been heard.
  const heard = said.slice(0, at === null ? said.length : at + 1);
  const text = heard.join(" ").trim();
  if (!text) return "";
  return text.endsWith(INTERRUPTED) ? text : `${text}\n\n${INTERRUPTED}`;
}

/** A cut-in with nothing usable: ask them to go on, and keep listening. */
export function emptyCutIn(): { say: string; listen: true; mute: false } {
  return { say: SORRY, listen: true, mute: false };
}

/** Two words, or a short command, are enough to treat as a real turn. */
export function usableWords(text: string): boolean {
  const said = text
    .split(/\s+/)
    .map((w) => w.replace(/[^a-z0-9]/gi, "").toLowerCase())
    .filter(Boolean);
  if (said.length >= 2) return true;
  return ["stop", "wait", "hold", "pause", "halt", "pip"].includes(said[0] ?? "");
}
