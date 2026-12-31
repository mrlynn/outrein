/** Settings › General: cut in on Talk with Pip by speaking. On until turned off. */
const KEY = "outrein.talkBarge";
export const TALK_BARGE_EVENT = "outrein-talk-barge";

export const talkBargeEnabled = () => localStorage.getItem(KEY) !== "false";

export function setTalkBargeEnabled(on: boolean) {
  localStorage.setItem(KEY, String(on));
  window.dispatchEvent(new Event(TALK_BARGE_EVENT));
}
