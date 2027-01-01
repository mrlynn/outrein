/** What Roost shows, worked out from the flat list of work every source gives. */
import type { RoostAlert, RoostWork } from "../api";
import { duration } from "./activityFeed";

const HOUR = 3_600_000;

export const midnight = (now = Date.now()) => new Date(now).setHours(0, 0, 0, 0);

/** One perch on the branch, and what the filter compares: an app, or an Outrein assistant. */
export const birdKey = (w: Pick<RoostWork, "source" | "who">) => (w.who ? `${w.source}:${w.who.id}` : w.source);

export const birdName = (w: Pick<RoostWork, "app" | "who">) => w.who?.name ?? w.app ?? "Outrein";

export interface Bird {
  key: string;
  name: string;
  who: RoostWork["who"];
  app: string | null;
  status: string;
  /** Working, or waiting for the person. */
  lit: boolean;
}

const clock = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/** Outrein first, then each assistant with something today, the ones that need you before the rest. */
export function birds(work: RoostWork[]): Bird[] {
  const by = new Map<string, RoostWork[]>([["outrein", []]]);
  for (const w of work) by.set(birdKey(w), [...(by.get(birdKey(w)) ?? []), w]);
  const out = [...by].map(([key, mine]) => {
    const waiting = mine.filter((w) => w.stage === "waiting").length;
    const working = mine.filter((w) => w.stage === "working").length;
    const last = Math.max(0, ...mine.map((w) => w.endedAt ?? 0));
    const lost = mine.some((w) => w.stage === "unheard" && w.endedAt === last);
    const status =
      [waiting && `${waiting} waiting`, working && `${working} working`].filter(Boolean).join(", ") ||
      (last ? `${lost ? "Last heard" : "Done"}, ${clock(last)}` : "Quiet today");
    return {
      bird: { key, name: mine[0] ? birdName(mine[0]) : "Outrein", who: mine[0]?.who ?? null, app: mine[0]?.app ?? null, status, lit: waiting + working > 0 },
      rank: [key === "outrein" ? 0 : 1, waiting ? 0 : 1, working ? 0 : 1, -last],
    };
  });
  out.sort((a, b) => a.rank.map((r, i) => r - b.rank[i]).find((d) => d !== 0) ?? 0);
  return out.map((o) => o.bird);
}

/**
 * What waits for the person, longest first. A wait nobody timed goes after
 * those, and pull requests go last, since nothing stands still for them.
 */
export function needs(work: RoostWork[]): RoostWork[] {
  const last = (w: RoostWork) => (w.kind === "pullRequest" ? 1 : 0);
  return work
    .filter((w) => w.stage === "waiting")
    .sort((a, b) => last(a) - last(b) || (a.since ?? Infinity) - (b.since ?? Infinity) || 0);
}

export const waited = (w: RoostWork, now = Date.now()) => (w.since === null ? "" : duration(w.since, now));

/** How long ago something began, in few words. It changes as you look. */
export function ago(at: number, now = Date.now()): string {
  const s = Math.max(0, Math.floor((now - at) / 1000));
  if (s < 5) return "just now";
  return s < 60 ? `${s} s ago` : `${duration(at, now)} ago`;
}

/** What goes on by itself now, the newest first. Pull requests are GitHub's. */
export const going = (work: RoostWork[]) =>
  work.filter((w) => w.stage === "working" && w.kind !== "pullRequest").sort((a, b) => (b.startedAt ?? 0) - (a.startedAt ?? 0));

/** Another tool's work can be gone to while its session is open, or when it is on the web. */
export const canOpen = (w: RoostWork) => !w.app || w.action === "goTo" || !!w.link;

/** The word for yes, when the wait can be answered here. */
export function yesWord(w: RoostWork): "Allow" | "Approve" | "Resume" | null {
  if (w.action === "allow" && w.askId) return "Allow";
  if (!w.recipeRunId) return null;
  return w.action === "approve" ? "Approve" : w.action === "resume" ? "Resume" : null;
}

export const WORDS = ["Nothing", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"];

export function headline(work: RoostWork[]): string {
  const n = needs(work).length;
  return n === 1 ? "One thing needs you" : n ? `${WORDS[n] ?? n} things need you` : "Nothing needs you";
}

const doing = (w: RoostWork) => (w.kind === "pullRequest" ? "checking" : "working on");
const inProject = (w: RoostWork) => (w.projectName ? `${w.title}, in ${w.projectName}` : w.title);

/** The sentences under the headline: where to start, and what goes on without you. */
export function summary(work: RoostWork[], now = Date.now()): string {
  const first = needs(work)[0];
  const working = work.filter((w) => w.stage === "working");
  const failed = work.filter((w) => w.stage === "failed").length;
  const ended = work.filter((w) => w.endedAt !== null && w.stage !== "unheard").length;
  const out: string[] = [];
  if (first) {
    const time = waited(first, now).toLowerCase();
    out.push(`Start with ${inProject(first)}.${time ? ` It has waited ${time}.` : ""}`);
  }
  if (working.length === 1) out.push(`${birdName(working[0])} is ${doing(working[0])} ${inProject(working[0])}.`);
  else if (working.length) out.push(`${working.length} jobs are going by themselves.`);
  if (!first && !working.length) {
    if (work.length && !ended) out.push("Nothing is known to be going on.");
    else if (!ended) out.push("When Pip or one of your assistants starts something, you'll see it here.");
    else out.push(ended === 1 ? "One job ended today." : `${ended} jobs ended today.`);
  }
  if (failed) out.push(failed === 1 ? "One failed." : `${failed} failed.`);
  return out.join(" ");
}

export type Tone = "finished" | "working" | "waiting" | "stopped" | "failed" | "unheard";

export interface Span {
  work: RoostWork;
  tone: Tone;
  from: number;
  to: number;
}

/** The hours the lanes cover: from the first thing that began today until now, two hours at least. */
export function hours(work: RoostWork[], now = Date.now()): { from: number; to: number; ticks: number[] } {
  const day = midnight(now);
  // A wait can be days old. It is drawn from the edge, rather than stretching the day.
  const begun = work.flatMap((w) => (w.startedAt === null || w.startedAt < day ? [] : [w.startedAt]));
  const first = new Date(Math.min(now - 2 * HOUR, ...begun));
  const from = first.setMinutes(0, 0, 0);
  const to = now;
  const step = Math.max(1, Math.ceil((to - from) / HOUR / 7));
  const ticks: number[] = [];
  for (let t = from; t < to - (step * HOUR) / 3; t += step * HOUR) ticks.push(t);
  return { from, to, ticks };
}

/** The stretches one piece of work takes up. The time before a wait is time it worked. */
export function spans(w: RoostWork, from: number, to: number): Span[] {
  const out: Span[] = [];
  const add = (tone: Tone, a: number, b: number) => {
    const start = Math.max(a, from);
    const end = Math.min(b, to);
    if (end >= start) out.push({ work: w, tone, from: start, to: end });
  };
  if (w.stage === "waiting") {
    if (w.since === null) return out;
    if (w.startedAt !== null && w.startedAt < w.since && w.since > from) add("finished", w.startedAt, w.since);
    add("waiting", w.since, to);
  } else if (w.startedAt !== null) {
    add(w.stage, w.startedAt, w.endedAt ?? to);
  }
  return out;
}

export interface Lane {
  key: string;
  name: string;
  who: RoostWork["who"];
  app: string | null;
  /** Work at the same time goes on rows of its own. */
  rows: Span[][];
}

export interface ProjectDay {
  id: string | null;
  name: string;
  line: string;
  waiting: boolean;
  lanes: Lane[];
}

function lanes(work: RoostWork[], from: number, to: number): Lane[] {
  const by = new Map<string, Lane>();
  const placed = work
    .map((w) => ({ w, s: spans(w, from, to) }))
    .filter((p) => p.s.length)
    .sort((a, b) => a.s[0].from - b.s[0].from);
  for (const { w, s } of placed) {
    const key = birdKey(w);
    const lane = by.get(key) ?? { key, name: birdName(w), who: w.who, app: w.app, rows: [] };
    by.set(key, lane);
    const row = lane.rows.find((r) => r[r.length - 1].to <= s[0].from);
    if (row) row.push(...s);
    else lane.rows.push([...s]);
  }
  return [...by.values()];
}

/** Each project with something today. The longest wait comes first, then what is going, then what ended last. */
export function projectDays(work: RoostWork[], now = Date.now()): ProjectDay[] {
  const { from, to } = hours(work, now);
  const by = new Map<string, RoostWork[]>();
  for (const w of work) {
    // A folder of another tool's that is no project here goes by its name.
    const id = w.projectName ? (w.projectId ?? `folder:${w.projectName}`) : "";
    by.set(id, [...(by.get(id) ?? []), w]);
  }
  const days = [...by].map(([id, mine]) => {
    const wait = needs(mine)[0];
    const going = mine.find((w) => w.stage === "working");
    const last = mine.filter((w) => w.endedAt !== null).sort((a, b) => b.endedAt! - a.endedAt!)[0];
    const line = wait
      ? `${wait.title} waits for you.`
      : going
        ? `${birdName(going)} is ${doing(going)} ${going.title}.`
        : `Last: ${last?.title ?? ""}`;
    return {
      day: { id: mine[0].projectName ? mine[0].projectId : null, name: id ? mine[0].projectName! : "Other work", line, waiting: !!wait, lanes: lanes(mine, from, to) },
      rank: [id ? 0 : 1, wait ? 0 : 1, wait ? (wait.since ?? now) : 0, going ? 0 : 1, -(last?.endedAt ?? 0)],
    };
  });
  days.sort((a, b) => a.rank.map((r, i) => r - b.rank[i]).find((d) => d !== 0) ?? 0);
  return days.map((d) => d.day);
}

const TONES: Record<Tone, string> = {
  finished: "finished",
  working: "working now",
  waiting: "waiting for you",
  stopped: "stopped",
  failed: "failed",
  unheard: "not heard from since",
};

/** What a stretch on a lane says to a screen reader, and on hover. */
export function spanLabel(s: Span): string {
  const tone = s.tone === "finished" && s.work.stage === "waiting" ? "worked" : TONES[s.tone];
  if (s.tone === "unheard") return `${s.work.title}, ${tone} ${clock(s.to)}`;
  const open = s.tone === "working" || s.tone === "waiting";
  return `${s.work.title}, ${tone}, ${open ? `since ${clock(s.from)}` : `${clock(s.from)} to ${clock(s.to)}`}`;
}

export const hourLabel = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "numeric" });

/** What notifications say. Several at once become one. */
export function alertNotices(alerts: RoostAlert[]): { title: string; body: string; chatId?: string }[] {
  const line = (a: RoostAlert) => [a.title, a.project].filter(Boolean).join(" · ");
  if (alerts.length > 2) {
    const from = [...new Set(alerts.map((a) => a.from))];
    return [{ title: `${alerts.length} things need you`, body: from.join(", ") }];
  }
  return alerts.map((a) => ({ title: `${a.from} needs you`, body: line(a), ...(a.chatId ? { chatId: a.chatId } : {}) }));
}
