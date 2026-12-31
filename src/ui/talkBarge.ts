/** Settings › General: cut in on Talk with Pip by speaking. On until turned off. */
const KEY = "outrein.talkBarge";
const LEVEL = "outrein.talkBargeSensitivity";
export const TALK_BARGE_EVENT = "outrein-talk-barge";

export type CutInSensitivity = "low" | "normal" | "high";

export const talkBargeEnabled = () => localStorage.getItem(KEY) !== "false";

export function setTalkBargeEnabled(on: boolean) {
  localStorage.setItem(KEY, String(on));
  window.dispatchEvent(new Event(TALK_BARGE_EVENT));
}

/** Low by default: room sounds should not stop Pip. */
export function talkBargeSensitivity(): CutInSensitivity {
  const saved = localStorage.getItem(LEVEL);
  return saved === "normal" || saved === "high" ? saved : "low";
}

export function setTalkBargeSensitivity(level: CutInSensitivity) {
  localStorage.setItem(LEVEL, level);
  window.dispatchEvent(new Event(TALK_BARGE_EVENT));
}
