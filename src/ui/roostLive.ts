/** What is going on now on Roost's board, for which job, and what happened lately. */
import type { RoostBoard, RoostBranch, RoostCard, RoostHand, RoostJob, RoostLoose, RoostPull, RoostStartJob, RoostWork } from "../api";
import { ago, birdName } from "./roost";
import { recencyOf, type Filters } from "./roostBoard";
import { CLOUD } from "./roostHand";

const DAY = 24 * 3_600_000;
/** What happened longer ago isn't recent. */
const RECENT = 7 * DAY;
/** Without an answer for this long, nobody knows what goes on. */
const LOST = 10_000;

/** How long ago, in words that also fit last week. */
export const past = (at: number, now: number) => (now - at < 2 * DAY ? ago(at, now).replace(/^Less/, "less") : `${Math.floor((now - at) / DAY)} days ago`);

/** The job Roost started a session for. It can't tell for one that began elsewhere. */
export function jobOf(card: RoostCard, w: RoostWork): RoostStartJob | null {
  const s = card.started;
  return s && s.session && s.tool === w.source && w.session?.startsWith(s.session) ? s.job : null;
}

/** The sessions at work at this moment. One that was only heard lately isn't. */
export const live = (card: RoostCard): RoostWork[] => card.work.filter((w) => w.stage === "working");

const DOING: Record<RoostStartJob, string> = { build: "building", test: "testing", review: "reviewing", fix: "fixing what was found" };
const PILL: Record<RoostStartJob, string> = { build: "Building now", test: "Testing now", review: "Reviewing now", fix: "Fixing now" };

/** "Claude Code is building". */
export function doing(card: RoostCard, w: RoostWork): string {
  const job = jobOf(card, w);
  return `${birdName(w)} is ${job ? DOING[job] : "at work"}`;
}

/** What the mark on a card with live work says. */
export function livePill(card: RoostCard): string | null {
  const jobs = [...new Set(live(card).map((w) => jobOf(card, w)))];
  return jobs.length ? (jobs.length === 1 && jobs[0] ? PILL[jobs[0]] : "Working now") : null;
}

/** The cards as they can be trusted when the board wasn't answered since `seen`: nothing on them is live. */
export function trusted(cards: RoostCard[], seen: number, now: number): RoostCard[] {
  if (now - seen < LOST) return cards;
  return cards.map((c) => (live(c).length ? { ...c, work: c.work.map((w) => (w.stage === "working" ? { ...w, stage: "unheard", step: null, endedAt: seen } : w)) } : c));
}

/** The newest commit GitHub knows of, and its branch. */
export function lastCommit(card: RoostCard): { at: number; branch: string } | null {
  const all = [...card.pulls.flatMap((p) => (p.pushed ? [{ at: p.pushed, branch: p.branch }] : [])), ...card.branches.map((b) => ({ at: b.at, branch: b.name }))];
  return all.sort((a, b) => b.at - a.at)[0] ?? null;
}

export interface CardBranch {
  name: string;
  /** When its newest commit on GitHub was made. */
  at: number | null;
}

/** The branches the work on a card is on. */
export function branchesOf(card: RoostCard): CardBranch[] {
  const all: CardBranch[] = [
    ...card.pulls.map((p) => ({ name: p.branch, at: p.pushed })),
    ...card.branches.map((b) => ({ name: b.name, at: b.at })),
    ...card.work.flatMap((w) => (w.branch ? [{ name: w.branch, at: null }] : [])),
  ];
  return all.filter((b, i) => b.name && all.findIndex((o) => o.name === b.name) === i);
}

export interface JobState {
  at: "live" | "waits" | "unheard" | "done" | "bad" | "begun" | "open";
  label: string;
  detail: string;
  /** The session it is about. */
  work: RoostWork | null;
}

/** The result of a job that counts: the one for the newest commit, or else the newest. */
const result = (pull: RoostPull | undefined, job: RoostJob) => {
  const all = (pull?.proofs ?? []).filter((p) => p.job === job).reverse();
  return all.find((p) => p.current) ?? all[0];
};

/** Whether a session is at work whose job Roost doesn't know. */
export const unknown = (card: RoostCard): RoostWork[] => card.work.filter((w) => !jobOf(card, w));

/** How far one of the three jobs on a card is. */
export function jobState(card: RoostCard, job: RoostJob, now: number): JobState {
  const say = (at: JobState["at"], label: string, detail = "", work: RoostWork | null = null): JobState => ({ at, label, detail, work });
  const work = card.work.find((w) => {
    const does = jobOf(card, w);
    return does === job || (does === "fix" && job === "build");
  });
  if (work?.stage === "waiting") return say("waits", "Waiting for you", `${birdName(work)} can't go on without your answer`, work);
  if (work?.stage === "working") return say("live", "Working now", doing(card, work), work);
  if (work) return say("unheard", "Not heard from", `${birdName(work)} was heard ${past(work.endedAt ?? now, now)}`, work);
  const pull = card.pulls[0];
  const open = () => (unknown(card).length && (job === "build" || pull) ? say("open", "Not known") : say("open", "Not started"));
  if (job !== "build") {
    const p = result(pull, job);
    if (!p) return open();
    if (!p.current) return say("open", "Out of date", "There is a newer commit since");
    return p.pass ? say("done", "Done") : say("bad", "Found problems");
  }
  if (card.column === "checking" || card.column === "done") return say("done", "Done");
  if (pull) return say("begun", "Begun", "Its pull request is a draft");
  if (card.branches.length) return say("begun", "Begun", "Its branch is on GitHub");
  if (card.handed) return say("begun", "Handed over", `${CLOUD[card.handed.to].name} got it ${past(card.handed.at, now)}`);
  if (!unknown(card).length && card.started?.job === "build") return say("begun", "Begun", "Nobody is at work on it now");
  return open();
}

export interface Latest {
  at: number;
  /** "Claude Code is building", or with the time after it, "Last commit". */
  text: string;
  live: boolean;
}

/** The last thing that is known to have happened on a card. */
export function latest(card: RoostCard, now: number): Latest | null {
  const on = live(card)[0];
  if (on) return { at: now, text: doing(card, on), live: true };
  const out: Latest[] = [];
  const add = (at: number | null | undefined, text: string) => at && out.push({ at, text, live: false });
  for (const w of card.work) {
    if (w.stage === "waiting") add(w.since, `${birdName(w)} asked you`);
    else add(w.endedAt, `${birdName(w)} was heard`);
  }
  for (const p of card.pulls) {
    if (p.asks) add(p.since, "A question for you came");
    for (const r of p.proofs) add(r.at, r.job === "test" ? "Tested" : "Reviewed");
  }
  add(lastCommit(card)?.at, "Last commit");
  if (card.handed) add(card.handed.at, `Handed to ${CLOUD[card.handed.to].name}`);
  add(card.ended, "Finished");
  return out.sort((a, b) => b.at - a.at)[0] ?? null;
}

export interface Recent {
  key: string;
  title: string;
  project: string | null;
  /** Empty when none is known. */
  branch: string;
  latest: Latest;
  hands: RoostHand[];
  /** Null for a branch that belongs to no card. */
  card: RoostCard | null;
  /** Where that branch is on GitHub. */
  link: string | null;
}

export const branchLink = (b: Pick<RoostBranch, "repo" | "name">) => `https://github.com/${b.repo}/tree/${b.name.split("/").map(encodeURIComponent).join("/")}`;

/** Cards and branches on which something happened lately, the newest first. */
export function recent(cards: RoostCard[], branches: RoostLoose[], hands: (c: RoostCard) => RoostHand[], now: number): Recent[] {
  const all: Recent[] = cards.flatMap((card) => {
    const l = latest(card, now);
    return l ? [{ key: card.id, title: card.title, project: card.projectName, branch: branchesOf(card)[0]?.name ?? "", latest: l, hands: hands(card), card, link: null }] : [];
  });
  for (const b of branches) {
    const by = b.by.map((x) => ({ key: x.source, name: x.app, who: null, app: x.app }));
    all.push({ key: `${b.repo}:${b.name}`, title: b.name, project: b.projectName, branch: "", latest: { at: b.at, text: "Last commit", live: false }, hands: by, card: null, link: branchLink(b) });
  }
  // A clock that is ahead elsewhere doesn't put it before what is live.
  const rank = (r: Recent) => (r.latest.live ? Infinity : Math.min(r.latest.at, now));
  return all.filter((r) => now - r.latest.at < RECENT).sort((a, b) => (rank(a) === rank(b) ? 0 : rank(b) - rank(a)));
}

/** The branches without a card that the board's filters let through. Such a branch has no stage, job, kind or state, so a filter on one of those leaves it out. */
export function looseFor(board: RoostBoard, f: Filters, query: string, now: number): RoostLoose[] {
  if (f.stages.length || f.jobs.length || f.kinds.length || f.states.length) return [];
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const hidden = board.projects.filter((p) => p.hidden).map((p) => p.name);
  return (board.branches ?? []).filter(
    (b) =>
      (b.projectName === null || !hidden.includes(b.projectName)) &&
      (!f.projects.length || (b.projectName !== null && f.projects.includes(b.projectName))) &&
      (!f.hands.length || b.by.some((x) => f.hands.includes(x.source))) &&
      (!f.recency.length || f.recency.includes(recencyOf(b.at, now))) &&
      words.every((w) => b.name.toLowerCase().includes(w)),
  );
}
