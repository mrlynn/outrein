/** What Roost's board shows, worked out from its cards. */
import type { RoostBoard, RoostBranch, RoostCard, RoostHand as Hand, RoostJob, RoostStartJob, RoostStarter, RoostProof, RoostPull, RoostWork } from "../api";
import { duration } from "./activityFeed";
import { WORDS, birdKey, birdName } from "./roost";

export type Column = RoostCard["column"];

export const COLUMNS: { id: Column; name: string; about: string }[] = [
  { id: "ideas", name: "Ideas", about: "Your cards and open issues" },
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
  const choice = board.choices.find((c) => c.card === card && c.job === job)
    ?? board.choices.find((c) => c.card === "" && c.job === job);
  return {
    hands: (choice?.who ?? []).map((key) => board.crew.find((h) => h.key === key) ?? { key, name: key === "unreadable-assignment" ? "Unreadable assignment — choose again" : key, who: null, app: key }),
    own: !!card && choice?.card === card,
  };
}

/** Those on a card, and those chosen for this card alone. The filter goes by them. */
const about = (board: RoostBoard, card: RoostCard): Hand[] => [
  ...hands(card),
  ...(["build", "test", "review"] as const).flatMap((job) => {
    const c = chosen(board, card.id, job);
    return c.own && card.column !== "done" ? c.hands : [];
  }),
];

const both = (hands: Hand[]) => hands.map((h) => h.name).join(" and ");

/** Who is meant to do what: "Claude Code builds, Codex tests". */
export function plan(board: RoostBoard, card: RoostCard): string {
  const say = (job: RoostJob, one: string, many: string) => {
    const { hands } = chosen(board, card.id, job);
    return hands.length ? [`${both(hands)} ${hands.length === 1 ? one : many}`] : [];
  };
  const names = (job: RoostJob) => both(chosen(board, card.id, job).hands);
  const checks = names("test") === names("review") ? say("test", "tests and reviews", "test and review") : [...say("test", "tests", "test"), ...say("review", "reviews", "review")];
  return [...say("build", "builds", "build"), ...checks].join(", ");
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

const KIND = { issue: "Issue", own: "Card", pullRequest: "Pull request", session: "" } as const;

export const place = (c: RoostCard) =>
  [c.projectName, c.number === null ? null : `${KIND[c.kind]}\u00a0${c.number}`].filter(Boolean).join(" · ");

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

/** The branch that shows that work on a card has begun, when nothing else does. */
export const pushed = (card: RoostCard): RoostBranch | null => (card.pulls.length || card.work.length || card.column === "done" ? null : (card.branches[0] ?? null));

/** GitHub's page for a new pull request from a branch, filled in. Nothing is made until the person says so there. */
export function newPull(card: RoostCard, b: RoostBranch): string {
  const at = (name: string) => name.split("/").map(encodeURIComponent).join("/");
  const body = card.kind === "issue" ? `Closes #${card.number}` : `For card ${card.id}`;
  return `https://github.com/${at(b.repo)}/compare/${at(b.base)}...${at(b.name)}?quick_pull=1&title=${encodeURIComponent(card.title)}&body=${encodeURIComponent(body)}`;
}

const slug = (title: string) => title.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 32).replace(/-$/, "");

const HOW = {
  test: "Test it by using it. Run it, and try to show that it doesn't do what was asked: unusual input, the steps around it, and what worked before.",
  review: "Review it by reading the change. Look for mistakes, for what is missing, and for tests or checks that were weakened to make it pass.",
} as const;

/** What the person wrote on their own card. */
const wish = (card: RoostCard) => [card.title, card.note].filter(Boolean).join("\n\n");

/** Asks for a result in the form that Roost reads (roost/proof.rs). */
function checkTask(card: RoostCard, pull: RoostPull, job: RoostProof["job"], who: Hand[]): string {
  const line = (result: string) => `<!-- roost:${job} ${result} ${pull.commit.slice(0, 7) || "COMMIT"} ${who.length === 1 ? who[0].key : "YOUR-NAME"} -->`;
  const fill = [
    pull.commit ? "If there is a newer commit by then, name that one." : "Put the first seven characters of the commit in place of COMMIT.",
    who.length === 1 ? null : "Put your own name in place of YOUR-NAME, such as `codex` or `claude-code`.",
  ].filter(Boolean).join(" ");
  return [
    `Please ${job} pull request ${pull.number}: ${pull.link}`,
    card.kind === "issue" ? `It is for issue ${card.number}: ${card.link}` : card.kind === "own" ? `It is for this:\n\n${wish(card)}` : null,
    `${HOW[job]} Judge the work itself, not what its author says about it.`,
    `Leave the result as a comment on the pull request. Its first line is exactly this when it is good:\n\n${line("pass")}\n\nAnd this when it isn't:\n\n${line("fail")}\n\n${fill}`,
    "Under it, list what you tried and what happened, one short line each. Leave out passwords and private data. If you couldn't check something, say so, and don't call it good.",
    "Don't push to it, approve it or merge it.",
  ].filter(Boolean).join("\n\n");
}

/** The newest result of a job. One about an older commit says little by now. */
export function proof(pull: RoostPull, job: RoostProof["job"]): RoostProof | null {
  const all = pull.proofs.filter((p) => p.job === job).reverse();
  return all.find((p) => p.current) ?? all[0] ?? null;
}

/** The results that say what is wrong with the newest commit. */
const bad = (pull: RoostPull) => (["test", "review"] as const).flatMap((j) => proof(pull, j) ?? []).filter((p) => p.current && !p.pass);

/** What an assistant that can be started is called. */
export const STARTER: Record<RoostStarter, string> = { "claude-code": "Claude Code", codex: "Codex" };

/** Eligible assigned agents; a missing assignment requires an explicit choice. */
export function startOptions(board: RoostBoard, card: RoostCard, job: RoostStartJob): RoostStarter[] {
  const wanted = chosen(board, card.id, job === "fix" ? "build" : job).hands.map((h) => h.key);
  return board.canStart.filter((id) => (job === "fix" || !wanted.length || wanted.includes(id)) && board.capabilities?.some((c) => c.version === 1 && c.agentId === id && c.enabled && c.availability === "available" && c.startJobs.includes(job)));
}

/** Multiple assigned candidates require a choice, even if only one is available. */
export function starter(board: RoostBoard, card: RoostCard, job: RoostStartJob): RoostStarter | null {
  if (job === "fix") return null;
  const wanted = chosen(board, card.id, job).hands;
  return wanted.length === 1 ? startOptions(board, card, job).find((id) => id === wanted[0].key) ?? null : null;
}

export function startLabel(board: RoostBoard, card: RoostCard, job: RoostStartJob): string {
  const id = starter(board, card, job);
  return id ? `Start ${STARTER[id]}` : "Choose an agent to start";
}

export function assignmentDetail(board: RoostBoard, card: RoostCard, job: RoostJob): string {
  const people = chosen(board, card.id, job).hands;
  return people.map((h) => {
    const c = board.capabilities?.find((c) => c.agentId === h.key);
    if (!c || c.version !== 1) return `${h.name}: capability unavailable; copy the task.`;
    if (!c.enabled) return `${h.name}: disabled in Connections.`;
    if (!c.startJobs.includes(job)) return `${h.name}${c.model ? ` · ${c.model}` : ""}: ${c.adapterId === "outrein" ? "native board launch is not available yet" : "observe only"}; copy the task.`;
    if (c.availability !== "available") return `${h.name}: command unavailable; existing work remains visible.`;
    return `${h.name}: can start here; model uses the provider's configured default.`;
  }).join(" ");
}

/** Whether an assistant can be started on it. What else is missing, the Start screen says. */
export function canStart(board: RoostBoard, card: RoostCard, job: RoostStartJob = "build"): boolean {
  if (!startOptions(board, card, job).length || card.work.length) return false;
  // What Roost started before can go on, also once its branch was pushed.
  const again = !!pushed(card) && card.branches.every((b) => b.name === card.started?.branch);
  if (job === "build") return card.mine && (again || card.column === "ideas" || card.column === "ready");
  const pull = card.pulls[0];
  if (card.column === "done" || !pull?.mine || !pull.commit || !(card.mine || card.kind === "pullRequest")) return false;
  return job !== "fix" || bad(pull).length > 0;
}

/** What to paste to an assistant so that it does its job on a card, in a way Roost can follow. */
export function task(card: RoostCard, job: RoostJob, who: Hand[] = []): string | null {
  const pull = card.pulls[0];
  if (job !== "build") return pull && card.column !== "done" ? checkTask(card, pull, job, who) : null;
  // Somebody is at it already.
  if (card.column === "done" || card.work.length) return null;
  const found = pull ? bad(pull) : [];
  if (pull && found.length) {
    return [
      `Please fix what was found in pull request ${pull.number}: ${pull.link}`,
      found.map((p) => `${p.job === "test" ? "Testing" : "The review"}: ${p.link}`).join("\n"),
      "Work on its own branch. If you disagree with a finding, answer it there instead of changing the code. Don't delete or weaken a test or a check to make it pass, and don't merge it.",
    ].join("\n\n");
  }
  if (pull) return `Please carry on with pull request ${pull.number}: ${pull.link}\n\nIt says: ${pull.detail}. Work on its own branch, and don't merge it.`;
  const branch = pushed(card);
  if (branch) {
    return [
      card.kind === "own" ? `Please carry on with card ${card.id}: ${wish(card)}` : `Please carry on with issue ${card.number}, "${card.title}": ${card.link}`,
      `Work on it has begun on the branch \`${branch.name}\` of ${branch.repo}. Look at what is there first, and stay on that branch.`,
      `When it is ready, open a pull request from it${card.kind === "issue" ? ` with "Closes #${card.number}" in its description` : ""}. Don't merge it.`,
    ].join("\n\n");
  }
  if (card.kind === "own") {
    return [
      `Please work on card ${card.id}: ${wish(card)}`,
      `If the work is in a Git repository, use a new branch named \`${[card.id, slug(card.title)].filter(Boolean).join("-")}\`, so that I can follow it. When it is ready, open a pull request from that branch. Don't merge it.`,
    ].join("\n\n");
  }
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
  if (card.kind === "issue" || card.kind === "own") {
    steps.push({ text: card.kind === "own" ? "You wrote it down" : `Issue ${card.number} is open`, at: reached > 0 ? "done" : "now" });
    steps.push({ text: card.column === "ready" ? "You want it next" : "You say start", at: at(1), gate: true });
  }
  steps.push({ text: card.column === "working" ? (going ? `${going} ${stuck ? `wait${several ? "" : "s"} for you` : `${several ? "are" : "is"} at work`}` : pushed(card) ? "Its branch is on GitHub, without a pull request yet" : "Its pull request is a draft") : reached > 2 ? "The work is done" : will("build") ? `${will("build")} will build it` : "Somebody builds it", at: at(2) });
  if (reached > 3) steps.push({ text: "Checking is over", at: "done" });
  else {
    if (card.column === "checking" && pull) steps.push({ text: `Pull request ${pull.number}: ${pull.detail.replace(/^./, (c) => c.toLowerCase())}`, at: "now" });
    for (const job of ["test", "review"] as const) {
      const p = pull && proof(pull, job);
      const good = !!p && p.current && p.pass;
      steps.push({ text: good ? (job === "test" ? "Testing went well" : "The review went well") : will(job) ? `${will(job)} will ${job} it` : `Somebody ${job}s it`, at: good ? "done" : "next" });
    }
  }
  steps.push({ text: "You say merge", at: reached > 3 ? "done" : "next", gate: true });
  steps.push({ text: "Done", at: reached === 4 ? "done" : "next" });
  return steps;
}
