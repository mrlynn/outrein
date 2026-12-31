/** Settings › General: which model answers Talk with Pip. Auto is the default. */
const KEY = "outrein.talkVoice";
export const TALK_VOICE_EVENT = "outrein-talk-voice";

export type TalkVoiceChoice = "auto" | "off" | string;

export const talkVoiceChoice = (): TalkVoiceChoice => localStorage.getItem(KEY) || "auto";

export function setTalkVoiceChoice(choice: TalkVoiceChoice) {
  if (!choice || choice === "auto") localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, choice);
  window.dispatchEvent(new Event(TALK_VOICE_EVENT));
}

export const talkTwoStageWanted = () => talkVoiceChoice() !== "off";
