/** A made-up call, for the preview and the tests. */
import type { Listening, ListenSources, Meeting, MeetingLine, Speaker } from "./api";

const say = (start: number, who: Speaker, text: string): MeetingLine => ({ start, end: start + 5, who, text });

export const CALL: Meeting = {
  conversationId: "call-1",
  app: "Zoom",
  live: false,
  startedAt: "2026-12-23T14:02:00Z",
  seconds: 2830,
  lines: [
    say(1148, "them", "Notarizing took most of a day last time, so I don't trust the thirteenth."),
    say(1157, "you", "Then let's give it the extra week."),
    say(1166, "them", "Okay. January twentieth for the beta, and we tell people this week."),
    say(1378, "them", "So the installer is signed now, and the download is about sixty megabytes."),
    say(1389, "you", "Good. Does it still need the right click to open it the first time?"),
    say(1395, "them", "No, that went away once it was notarized."),
    say(1400, "them", "You just drag it over and open it."),
    say(1411, "them", "The thing I would still like is a short video, a minute at most, for the page."),
    say(1424, "you", "I can record that on Thursday if somebody writes the script."),
    say(1432, "them", "I'll write it. You'll have it by Wednesday night."),
  ],
};

export const LISTENING: Listening = {
  conversationId: "call-1",
  app: "Zoom",
  phase: "listening",
  since: null,
  download: null,
  note: null,
  silent: [],
};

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
  modelReady: false,
};

export const NOTES = `The call was about when to open the beta and what the download page still needs.

**Decided**

- The beta opens January 20, a week later than planned. [19:26]
- The page gets a video of a minute at most. [23:31]

**To do**

- [ ] You: record the video on Thursday. [23:44]
- [ ] No owner named: write the video script by Wednesday night. [23:52]
- [ ] No owner named: tell people the new date this week. [19:26]`;
