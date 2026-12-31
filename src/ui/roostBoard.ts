/** What Roost's board shows, worked out from its cards. */
import type { RoostCard, RoostWork } from "../api";
import { duration } from "./activityFeed";
import { WORDS, birdKey, birdName } from "./roost";

export type Column = RoostCard["column"];

export const COLUMNS: { id: Column; name: string; about: string }[] = [
  { id: "ideas", name: "Ideas", about: "Your open issues" },
  { id: "ready", name: "Ready", about: "You want these next" },
  { id: "working", name: "Working", about: "Someone is on it" },
  { id: "checking", name: "Checking", about: "Its pull request is open" },
  { id: "done", name: "Done", about: "Finished today" },
];

/** An assistant on a card, or on the row to pick from. */
export interface Hand {
  key: string;
  name: string;
  who: RoostWork["who"];
  app: string | null;
}

/** The assistants on a card: those at work on it, then those its commits name. */
export function hands(card: RoostCard): Hand[] {
  const all = [
    ...card.work.map((w) => ({ key: birdKey(w), name: birdName(w), who: w.who, app: w.app })),
    ...card.by.map((b) => ({ key: b.source, name: b.app, who: null, app: b.app })),
  ];
  return all.filter((h, i) => all.findIndex((o) => o.key === h.key) === i);
}

/** Every assistant on the board, by name, with Outrein first. */
export function crew(cards: RoostCard[]): Hand[] {
  const all = new Map(cards.flatMap(hands).map((h) => [h.key, h]));
  const last = (h: Hand) => (h.key === "outrein" ? "" : h.name.toLowerCase());
  return [...all.values()].sort((a, b) => last(a).localeCompare(last(b)));
}

/** A session that waits for the person comes before a pull request that does. */
export function waits(card: RoostCard): { detail: string; since: number | null; work: RoostWork | null } | null {
  const work = card.work.find((w) => w.stage === "waiting");
  if (work) return { detail: work.detail, since: work.since, work };
  const pull = card.pulls.find((p) => p.waiting);
  return pull ? { detail: pull.detail, since: pull.since, work: null } : null;
}

/** The cards of one column. Those that need you come first, the longest wait on top. */
export function inColumn(cards: RoostCard[], column: Column): RoostCard[] {
  const rank = (c: RoostCard) => {
    const w = waits(c);
    return w ? (w.since ?? Number.MAX_SAFE_INTEGER - 1) : Number.MAX_SAFE_INTEGER;
  };
  return cards.filter((c) => c.column === column).sort((a, b) => rank(a) - rank(b));
}

/** The cards that any of the picked assistants is on. With none picked, all of them. */
export const withHands = (cards: RoostCard[], picked: string[]) =>
  picked.length ? cards.filter((c) => hands(c).some((h) => picked.includes(h.key))) : cards;

export const place = (c: RoostCard) =>
  [c.projectName, c.number === null ? null : `${c.kind === "issue" ? "Issue" : "Pull request"}\u00a0${c.number}`].filter(Boolean).join(" · ");

export function boardHeadline(cards: RoostCard[]): string {
  const n = cards.filter(waits).length;
  return n === 1 ? "One card needs you" : n ? `${WORDS[n] ?? n} cards need you` : "Nothing needs you";
}

export function boardSummary(cards: RoostCard[], now = Date.now()): string {
  const waiting = cards.flatMap((card) => {
    const w = waits(card);
    return w ? [{ card, ...w }] : [];
  });
  // An assistant stands still for the first kind.
  const first = waiting.sort((a, b) => (a.work ? 0 : 1) - (b.work ? 0 : 1) || (a.since ?? Infinity) - (b.since ?? Infinity) || 0)[0];
  const going = cards.filter((c) => c.work.some((w) => w.stage === "working")).length;
  const done = cards.filter((c) => c.column === "done").length;
  const out: string[] = [];
  if (first) out.push(`Start with ${first.card.title}.${first.since === null ? "" : ` It has waited ${duration(first.since, now).toLowerCase()}.`}`);
  if (going) out.push(going === 1 ? "One card is being worked on." : `${WORDS[going] ?? going} cards are being worked on.`);
  if (done) out.push(done === 1 ? "One was finished today." : `${WORDS[done] ?? done} were finished today.`);
  return out.join(" ") || "Cards move by themselves when an assistant starts, opens a pull request or finishes.";
}
