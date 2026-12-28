/** A made-up call, for the preview and the tests. */
import type { Listening, ListenModels, ListenSources, Meeting, MeetingFound, MeetingLine, MeetingRow } from "./api";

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

/** Days before now, at an hour, so the headings stay true. */
const ago = (days: number, hour: number, minute = 0) => {
  const d = new Date();
  d.setDate(d.getDate() - days);
  d.setHours(hour, minute, 0, 0);
  return d.toISOString();
};
const met = (conversationId: string, title: string, startedAt: string, minutes: number, over: Partial<MeetingRow> = {}): MeetingRow => ({
  conversationId,
  title,
  app: "Zoom",
  live: false,
  startedAt,
  seconds: minutes * 60,
  projectId: null,
  people: [],
  unnamed: 0,
  ...over,
});

export const MEETINGS: MeetingRow[] = [
  met("call-4", "Zoom call, 10:30 AM", ago(1, 10, 30), 94, { people: ["Priya"], unnamed: 1 }),
  met("call-1", "Launch planning", ago(5, 14, 2), 47, { people: ["Dana", "Theo"], projectId: "pp1" }),
  met("call-2", "Contract check-in", ago(6, 9), 28, { app: "Google Meet", people: ["Priya"] }),
  met("call-3", "Google Meet call", ago(48, 16, 15), 36, { app: "Google Meet", unnamed: 2 }),
];

/** Searches the made-up calls the way the app does: the first few lines with the word in them. */
export function findSaid(query: string): MeetingFound[] {
  const word = query.toLowerCase();
  const said: [string, number, string, string][] = [
    ...CALL.lines.map((l): [string, number, string, string] => ["call-1", l.start, l.who === "you" ? "You" : NAMES[l.speaker as 1 | 2], l.text]),
    ["call-2", 712, "Priya", "We can sign before the beta if the scope stays as it is."],
  ];
  const out: MeetingFound[] = [];
  for (const [conversationId, start, who, text] of said) {
    const i = text.toLowerCase().indexOf(word);
    if (i < 0) continue;
    const line = { start, who, snippet: `${text.slice(0, i)}\u0002${text.slice(i, i + word.length)}\u0003${text.slice(i + word.length)}` };
    const f = out.find((o) => o.conversationId === conversationId);
    if (f) f.lines.push(line);
    else out.push({ conversationId, lines: [line], more: 0 });
  }
  return out;
}
