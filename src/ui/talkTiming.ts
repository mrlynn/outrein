/** Settings › General: show how long a Talk turn took. Off until turned on. */
const KEY = "outrein.talkTiming";
export const TALK_TIMING_EVENT = "outrein-talk-timing";

export const talkTimingShown = () => localStorage.getItem(KEY) === "true";

export function setTalkTimingShown(on: boolean) {
  localStorage.setItem(KEY, String(on));
  window.dispatchEvent(new Event(TALK_TIMING_EVENT));
}

export interface TalkTiming {
  pauseMs?: number | null;
  transcribeMs?: number | null;
  routeMs?: number | null;
  route?: string | null;
  voiceFirstMs?: number | null;
  mainWaitMs?: number | null;
  promptMs?: number | null;
  promptTokens?: number | null;
  firstTokenMs?: number | null;
  tokensPerSec?: number | null;
  ttsFirstMs?: number | null;
  totalMs?: number | null;
  voiceModel?: string | null;
  voiceWarm?: boolean | null;
  mainModel?: string | null;
  mainWarm?: boolean | null;
  ttsModel?: string | null;
  ttsWarm?: boolean | null;
  memoryPressure?: string | null;
  swapUsedMb?: number | null;
}

const ms = (n?: number | null) => (n == null ? "—" : n < 1000 ? `${Math.round(n)} ms` : `${(n / 1000).toFixed(1)} s`);
const warm = (flag?: boolean | null) => (flag == null ? "" : flag ? "warm" : "cold");

/** One quiet line: the total, and the stage that took the longest. */
export function timingLine(t: TalkTiming): string {
  const total = t.totalMs ?? t.ttsFirstMs;
  return total == null ? "Timing this turn…" : `${ms(total)} to first sound`;
}

/** The full breakdown, for the popover and the log. */
export function timingRows(t: TalkTiming): [string, string][] {
  const rows: [string, string][] = [
    ["End of pause", ms(t.pauseMs ?? 0)],
    ["Transcription", ms(t.transcribeMs)],
    ["Routing", t.route ? `${t.route} · ${ms(t.routeMs)}` : ms(t.routeMs)],
    ["Voice model first token", ms(t.voiceFirstMs)],
    ["Main model wait", ms(t.mainWaitMs)],
    ["Prompt processing", t.promptTokens != null ? `${ms(t.promptMs)} · ${t.promptTokens} tokens` : ms(t.promptMs)],
    ["First token", ms(t.firstTokenMs)],
    ["Generation", t.tokensPerSec != null ? `${t.tokensPerSec.toFixed(1)} tok/s` : "—"],
    ["TTS first audio", ms(t.ttsFirstMs)],
    ["Total", ms(t.totalMs)],
  ];
  if (t.voiceModel) rows.push(["Voice model", `${t.voiceModel}${t.voiceWarm == null ? "" : ` · ${warm(t.voiceWarm)}`}`]);
  if (t.mainModel) rows.push(["Chat model", `${t.mainModel}${t.mainWarm == null ? "" : ` · ${warm(t.mainWarm)}`}`]);
  if (t.ttsModel) rows.push(["Voice", `${t.ttsModel}${t.ttsWarm == null ? "" : ` · ${warm(t.ttsWarm)}`}`]);
  if (t.memoryPressure || t.swapUsedMb != null) {
    rows.push(["This Mac", [t.memoryPressure, t.swapUsedMb != null ? `${Math.round(t.swapUsedMb)} MB swap` : null].filter(Boolean).join(" · ")]);
  }
  return rows;
}
