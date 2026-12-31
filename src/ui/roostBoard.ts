/** What Roost's board shows, worked out from its cards. */
import type { RoostBoard, RoostCard, RoostHand as Hand, RoostJob, RoostWork } from "../api";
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

/** The assistants on a card: those at work on it, then those its commits name. */
export function hands(card: RoostCard): Hand[] {
  const all = [
    ...card.work.map((w) => ({ key: birdKey(w), name: birdName(w), who: w.who, app: w.app })),
    ...card.by.map((b) => ({ key: b.source, name: b.app, who: null, app: b.app })),
  ];
  return all.filter((h, i) => all.findIndex((o) => o.key === h.key) === i);
}

/** Who the person wants for a job on a card. `own` when it was chosen for this card alone. */
export function chosen(board: RoostBoard, card: string, job: RoostJob): { hands: Hand[]; own: boolean } {
  const of = (id: string) => {
    const keys = board.choices.find((c) => c.card === id && c.job === job)?.who ?? [];
    // One that was deleted or turned off since isn't there any more.
    return board.crew.filter((h) => keys.includes(h.key));
  };
  const mine = card ? of(card) : [];
  return mine.length ? { hands: mine, own: true } : { hands: of(""), own: false };
}

/** Those on a card, and those chosen for this card alone. The filter goes by them. */
const about = (board: RoostBoard, card: RoostCard): Hand[] => [
  ...hands(card),
  ...(["build", "check"] as const).flatMap((job) => {
    const c = chosen(board, card.id, job);
    return c.own && card.column !== "done" ? c.hands : [];
  }),
];

const both = (hands: Hand[]) => hands.map((h) => h.name).join(" and ");

/** Who is meant to do what: "Claude Code builds, Codex checks". */
export function plan(board: RoostBoard, card: RoostCard): string {
  const say = (job: RoostJob, one: string, many: string) => {
    const { hands } = chosen(board, card.id, job);
    return hands.length ? [`${both(hands)} ${hands.length === 1 ? one : many}`] : [];
  };
  return [...say("build", "builds", "build"), ...say("check", "checks", "check")].join(", ");
}

/** Every assistant on the board, by name, with Outrein first. */
export function crew(board: RoostBoard): Hand[] {
  const all = new Map(board.cards.flatMap((c) => about(board, c)).map((h) => [h.key, h]));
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
export const withHands = (board: RoostBoard, picked: string[]) =>
  picked.length ? board.cards.filter((c) => about(board, c).some((h) => picked.includes(h.key))) : board.cards;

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

const slug = (title: string) => title.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 32).replace(/-$/, "");

/** What to paste to an assistant so that it does its job on a card, in a way Roost can follow. */
export function task(card: RoostCard, job: RoostJob): string | null {
  const pull = card.pulls[0];
  if (job === "check") {
    if (!pull) return null;
    return [
      `Please check pull request ${pull.number}: ${pull.link}`,
      card.kind === "issue" ? `It is for issue ${card.number}: ${card.link}` : null,
      "Read the change and try it. Say what is wrong or missing, and what you checked. Don't push to it, approve it or merge it.",
    ].filter(Boolean).join("\n\n");
  }
  // Somebody is at it already.
  if (card.column === "done" || card.work.length) return null;
  if (pull) return `Please carry on with pull request ${pull.number}: ${pull.link}\n\nIt says: ${pull.detail}. Work on its own branch, and don't merge it.`;
  return [
    `Please work on issue ${card.number}, "${card.title}": ${card.link}`,
    `Use a new branch named \`${[card.number, slug(card.title)].filter(Boolean).join("-")}\`, so that I can follow the work.`,
    `When it is ready, open a pull request with "Closes #${card.number}" in its description. Don't merge it.`,
  ].join("\n\n");
}

export interface Step {
  text: string;
  at: "done" | "now" | "next";
  /** It waits for the person's yes. */
  gate?: boolean;
}

/** The way of a card across the board, as far as Roost knows it. */
export function way(board: RoostBoard, card: RoostCard): Step[] {
  const reached = COLUMNS.findIndex((c) => c.id === card.column);
  const at = (i: number) => (reached > i ? "done" : reached === i ? "now" : "next");
  const going = [...new Set(card.work.map(birdName))].join(" and ");
  const several = new Set(card.work.map(birdKey)).size > 1;
  const stuck = card.work.some((w) => w.stage === "waiting");
  const will = (job: RoostJob) => both(chosen(board, card.id, job).hands);
  const pull = card.pulls[0];
  const steps: Step[] = [];
  if (card.kind === "issue") {
    steps.push({ text: `Issue ${card.number} is open`, at: reached > 0 ? "done" : "now" });
    steps.push({ text: card.column === "ready" ? "You want it next" : "You say start", at: at(1), gate: true });
  }
  steps.push({ text: card.column === "working" ? (going ? `${going} ${stuck ? `wait${several ? "" : "s"} for you` : `${several ? "are" : "is"} at work`}` : "Its pull request is a draft") : reached > 2 ? "The work is done" : will("build") ? `${will("build")} will build it` : "Somebody builds it", at: at(2) });
  steps.push({ text: card.column === "checking" && pull ? `Pull request ${pull.number}: ${pull.detail.replace(/^./, (c) => c.toLowerCase())}` : reached > 3 ? "Checking is over" : will("check") ? `${will("check")} will check it` : "Somebody checks it", at: at(3) });
  steps.push({ text: "You say merge", at: reached > 3 ? "done" : "next", gate: true });
  steps.push({ text: "Done", at: reached === 4 ? "done" : "next" });
  return steps;
}
