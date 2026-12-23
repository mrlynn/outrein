/** A made-up call, for the preview and the tests. */
import type { Listening, ListenModels, ListenSources, Meeting, MeetingLine } from "./api";

/** "you", or the number of a voice on the other side. */
const say = (start: number, who: "you" | number, text: string): MeetingLine => ({ start, end: start + 5, who: who === "you" ? "you" : "them", speaker: who === "you" ? null : who, text });

export const CALL: Meeting = {
  conversationId: "call-1",
  app: "Zoom",
  live: false,
  startedAt: "2026-12-23T14:02:00Z",
  seconds: 2830,
  lines: [
    say(1148, 1, "Notarizing took most of a day last time, so I don't trust the thirteenth."),
    say(1157, "you", "Then let's give it the extra week."),
    say(1166, 1, "Okay. January twentieth for the beta, and we tell people this week."),
    say(1378, 2, "So the installer is signed now, and the download is about sixty megabytes."),
    say(1389, "you", "Good. Does it still need the right click to open it the first time?"),
    say(1395, 2, "No, that went away once it was notarized."),
    say(1400, 2, "You just drag it over and open it."),
    say(1411, 1, "The thing I would still like is a short video, a minute at most, for the page."),
    say(1424, "you", "I can record that on Thursday if somebody writes the script."),
    say(1432, 2, "I'll write it. You'll have it by Wednesday night."),
  ],
  names: {},
};

export const LISTENING: Listening = {
  conversationId: "call-1",
  app: "Zoom",
  phase: "listening",
  since: null,
  note: null,
  silent: [],
};

export const MISSING: ListenModels = {
  models: [
    { kind: "words", name: "Qwen3-ASR-0.6B", done: 0, total: 1_019_142_080, ready: false },
    { kind: "voices", name: "Nemotron-3-Diarization", done: 0, total: 107_012_128, ready: false },
  ],
  running: false,
  bytesPerSec: 0,
  error: null,
};

/** On their way: this much of the first. */
export const coming = (done: number): ListenModels => ({ ...MISSING, running: true, bytesPerSec: 14e6, models: [{ ...MISSING.models[0], done }, MISSING.models[1]] });

export const HERE: ListenModels = { ...MISSING, models: MISSING.models.map((m) => ({ ...m, done: m.total, ready: true })) };

export const NAMES = { 1: "Dana", 2: "Theo" };

export const SOURCES: ListenSources = {
  problem: null,
  apps: [
    { key: "zoom", name: "Zoom", calling: true },
    { key: "chrome", name: "Chrome", calling: false },
  ],
  microphones: [
    { name: "MacBook Pro Microphone", usual: true },
    { name: "Studio Display Microphone", usual: false },
  ],
  models: HERE,
};

export const NOTES = `The call was about when to open the beta and what the download page still needs.

**Decided**

- The beta opens January 20, a week later than planned. [19:26]
- The page gets a video of a minute at most. [23:31]

**To do**

- [ ] You: record the video on Thursday. [23:44]
- [ ] Theo: write the video script by Wednesday night. [23:52]
- [ ] No owner named: tell people the new date this week. [19:26]`;
