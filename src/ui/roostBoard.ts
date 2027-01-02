/** What Roost's board shows, worked out from its cards. */
import type { RoostBoard, RoostBranch, RoostCard, RoostHand as Hand, RoostJob, RoostStartJob, RoostStarter, RoostProof, RoostPull, RoostWork } from "../api";
import { duration } from "./activityFeed";
import { WORDS, birdKey, birdName } from "./roost";
import { doing, jobOf, live } from "./roostLive";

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
export function waits(card: RoostCard): { detail: string; since: number | null; work: RoostWork | null; asks: RoostPull["asks"] } | null {
  const work = card.work.find((w) => w.stage === "waiting");
  if (work) return { detail: work.detail, since: work.since, work, asks: null };
  const pull = card.pulls.find((p) => p.waiting && p.asks) ?? card.pulls.find((p) => p.waiting);
  return pull ? { detail: pull.detail, since: pull.since, work: null, asks: pull.asks } : null;
}

/** The cards of one column. Those that need you come first, the longest wait on top, then those with live work. */
export function inColumn(cards: RoostCard[], column: Column): RoostCard[] {
  const rank = (c: RoostCard) => {
    const w = waits(c);
    return w ? (w.since ?? Number.MAX_SAFE_INTEGER - 2) : Number.MAX_SAFE_INTEGER - (live(c).length ? 1 : 0);
  };
  return cards.filter((c) => c.column === column).sort((a, b) => rank(a) - rank(b));
}

/** The cards that any of the picked assistants is on. With none picked, all of them. */
export const withHands = (board: RoostBoard, picked: string[]) =>
  picked.length ? board.cards.filter((c) => about(board, c).some((h) => picked.includes(h.key))) : board.cards;

/** Whether anything waits for the person, is actively being worked on, or neither. */
export type CardState = "needsYou" | "active" | "idle";

export const STATE_LABEL: Record<CardState, string> = { needsYou: "Needs you", active: "Active now", idle: "Idle" };

export function cardState(card: RoostCard): CardState {
  if (waits(card)) return "needsYou";
  return card.work.some((w) => w.stage === "working") ? "active" : "idle";
}

/** How long ago a card last changed: a session, a pull request or a branch. */
export function lastActivity(card: RoostCard): number | null {
  const times = [
    ...card.work.flatMap((w) => [w.startedAt, w.since, w.endedAt]),
    ...card.pulls.flatMap((p) => [p.since, p.pushed, ...p.proofs.map((pr) => pr.at)]),
    ...card.branches.map((b) => b.at),
    card.handed?.at ?? null,
    card.ended,
  ].filter((t): t is number => t !== null && t !== undefined);
  return times.length ? Math.max(...times) : null;
}

export type Recency = "today" | "week" | "older";

export const RECENCY_LABEL: Record<Recency, string> = { today: "Today", week: "This week", older: "Older" };

/** When a card last changed, against today and the last seven days. Work going on right now is today's. */
export function recency(card: RoostCard, now: number): Recency | null {
  if (card.work.some((w) => w.stage === "working")) return "today";
  const at = lastActivity(card);
  return at === null ? null : recencyOf(at, now);
}

export function recencyOf(at: number, now: number): Recency {
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  if (at >= start.getTime()) return "today";
  return now - at <= 7 * 24 * 3_600_000 ? "week" : "older";
}

export const JOB_LABEL: Record<RoostJob, string> = { build: "Builds", test: "Tests", review: "Reviews" };

export const KIND_LABEL: Record<RoostCard["kind"], string> = { issue: "Issue", own: "Own card", pullRequest: "Pull request", session: "Session" };

/** Who does this job on a card: chosen for it alone, and, for building, who is at work on it. The board's default plan doesn't count: nobody is on it yet. */
function handsForJob(board: RoostBoard, card: RoostCard, job: RoostJob): Hand[] {
  const c = chosen(board, card.id, job);
  const chosenHands = c.own && card.column !== "done" ? c.hands : [];
  if (job !== "build") return chosenHands;
  const doing = hands(card);
  return [...doing, ...chosenHands].filter((h, i, all) => all.findIndex((o) => o.key === h.key) === i);
}

/** Every filter a card can be narrowed by. Empty lists mean "any". */
export interface Filters {
  projects: string[];
  stages: Column[];
  hands: string[];
  jobs: RoostJob[];
  kinds: RoostCard["kind"][];
  states: CardState[];
  recency: Recency[];
}

export const NO_FILTERS: Filters = { projects: [], stages: [], hands: [], jobs: [], kinds: [], states: [], recency: [] };

export const hasFilters = (f: Filters): boolean => Object.values(f).some((v) => v.length > 0);

/** Whether a card has anybody among the picked assistants doing one of the picked jobs. */
function matchesCrew(board: RoostBoard, card: RoostCard, f: Filters): boolean {
  if (!f.hands.length && !f.jobs.length) return true;
  const jobs = f.jobs.length ? f.jobs : (["build", "test", "review"] as const);
  return jobs.some((job) => {
    const keys = handsForJob(board, card, job).map((h) => h.key);
    return f.hands.length ? keys.some((k) => f.hands.includes(k)) : keys.length > 0;
  });
}

/** The cards left once every filter is applied. */
export function filtered(board: RoostBoard, cards: RoostCard[], f: Filters, now: number): RoostCard[] {
  return cards.filter(
    (c) =>
      (!f.projects.length || (c.projectName !== null && f.projects.includes(c.projectName))) &&
      (!f.stages.length || f.stages.includes(c.column)) &&
      (!f.kinds.length || f.kinds.includes(c.kind)) &&
      matchesCrew(board, c, f) &&
      (!f.states.length || f.states.includes(cardState(c))) &&
      (!f.recency.length || (recency(c, now) !== null && f.recency.includes(recency(c, now)!))),
  );
}

/** One chip for each active filter, so every one can be cleared on its own. */
export function chips(board: RoostBoard, f: Filters): { key: string; label: string; clear: Filters }[] {
  const crewName = (key: string) => crew(board).find((h) => h.key === key)?.name ?? key;
  const out: { key: string; label: string; clear: Filters }[] = [];
  for (const p of f.projects) out.push({ key: `project:${p}`, label: p, clear: { ...f, projects: f.projects.filter((x) => x !== p) } });
  for (const s of f.stages) out.push({ key: `stage:${s}`, label: COLUMNS.find((c) => c.id === s)?.name ?? s, clear: { ...f, stages: f.stages.filter((x) => x !== s) } });
  for (const h of f.hands) out.push({ key: `hand:${h}`, label: crewName(h), clear: { ...f, hands: f.hands.filter((x) => x !== h) } });
  for (const j of f.jobs) out.push({ key: `job:${j}`, label: JOB_LABEL[j], clear: { ...f, jobs: f.jobs.filter((x) => x !== j) } });
  for (const k of f.kinds) out.push({ key: `kind:${k}`, label: KIND_LABEL[k], clear: { ...f, kinds: f.kinds.filter((x) => x !== k) } });
  for (const s of f.states) out.push({ key: `state:${s}`, label: STATE_LABEL[s], clear: { ...f, states: f.states.filter((x) => x !== s) } });
  for (const r of f.recency) out.push({ key: `recency:${r}`, label: RECENCY_LABEL[r], clear: { ...f, recency: f.recency.filter((x) => x !== r) } });
  return out;
}

/** Why an empty result came up, naming the filters that did it. */
export function emptyReason(board: RoostBoard, f: Filters): string {
  const labels = chips(board, f).map((c) => c.label);
  if (!labels.length) return "No card has that title or number.";
  return `Nothing matches ${labels.join(", ")}.`;
}

/** The cards with all these words in their title, or with this number: `217`, `#217`, `roost-7`. */
export function matching(cards: RoostCard[], query: string): RoostCard[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return cards;
  return cards.filter((c) => {
    const title = c.title.toLowerCase();
    const numbers = [c.number, ...c.pulls.map((p) => p.number)];
    return words.every((w) => title.includes(w) || numbers.some((n) => n !== null && w.replace(/^#/, "") === String(n)) || (c.kind === "own" && w === c.id));
  });
}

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
  const first = waiting.sort((a, b) => (a.work || a.asks ? 0 : 1) - (b.work || b.asks ? 0 : 1) || (a.since ?? Infinity) - (b.since ?? Infinity) || 0)[0];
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

export const slug = (title: string) => title.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 32).replace(/-$/, "");

const HOW = {
  test: "Test it by using it. Run it, and try to show that it doesn't do what was asked: unusual input, the steps around it, and what worked before.",
  review: "Review it by reading the change. Look for mistakes, for what is missing, and for tests or checks that were weakened to make it pass.",
} as const;

/** What the person wrote on their own card. */
export const wish = (card: RoostCard) => [card.title, card.note].filter(Boolean).join("\n\n");

/** How one that isn't on this Mac can tell Roost that it waits (roost/status.rs). */
function askHow(who: Hand[]): string {
  const one = who.length === 1;
  return statusHow(one ? who[0].key : "YOUR-NAME", one ? "" : "Put your own name in place of YOUR-NAME, such as `codex` or `claude`. ");
}

export function statusHow(name: string, fill = ""): string {
  return [
    `If you can't go on without my answer once the pull request is open, ask me where we talk, and also leave a comment on the pull request. Its first line is exactly this:\n\n<!-- roost:status waiting ${name} -->`,
    `${fill}Under it, write the question in a sentence or two, without passwords or private data. When you go on without a new commit, comment \`<!-- roost:status working ${name} -->\`.`,
  ].join("\n\n");
}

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

/** Who would start: the one chosen for the job, or else the first that can. A fix is work for who builds. */
export function starter(board: RoostBoard, card: RoostCard, job: RoostStartJob): RoostStarter {
  const wanted = chosen(board, card.id, job === "fix" ? "build" : job).hands.map((h) => h.key);
  return board.canStart.find((t) => wanted.includes(t)) ?? board.canStart[0] ?? "claude-code";
}

/** Whether an assistant can be started on it. What else is missing, the Start screen says. */
export function canStart(board: RoostBoard, card: RoostCard, job: RoostStartJob = "build"): boolean {
  if (!board.canStart.length || card.work.length) return false;
  // What Roost started before can go on, also once its branch was pushed.
  const again = !!pushed(card) && card.branches.every((b) => b.name === card.started?.branch);
  if (job === "build") return card.mine && !card.handed && (again || card.column === "ideas" || card.column === "ready");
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
  if (pull) return `Please carry on with pull request ${pull.number}: ${pull.link}\n\n${pull.asks ? "A question for me is open in its comments" : `It says: ${pull.detail}`}. Work on its own branch, and don't merge it.\n\n${askHow(who)}`;
  const branch = pushed(card);
  if (branch) {
    return [
      card.kind === "own" ? `Please carry on with card ${card.id}: ${wish(card)}` : `Please carry on with issue ${card.number}, "${card.title}": ${card.link}`,
      `Work on it has begun on the branch \`${branch.name}\` of ${branch.repo}. Look at what is there first, and stay on that branch.`,
      `When it is ready, open a pull request from it${card.kind === "issue" ? ` with "Closes #${card.number}" in its description` : ""}. Don't merge it.`,
      askHow(who),
    ].join("\n\n");
  }
  if (card.kind === "own") {
    return [
      `Please work on card ${card.id}: ${wish(card)}`,
      `If the work is in a Git repository, use a new branch named \`${[card.id, slug(card.title)].filter(Boolean).join("-")}\`, so that I can follow it. When it is ready, open a pull request from that branch. Don't merge it.`,
      askHow(who),
    ].join("\n\n");
  }
  return [
    `Please work on issue ${card.number}, "${card.title}": ${card.link}`,
    `Use a new branch named \`${[card.number, slug(card.title)].filter(Boolean).join("-")}\`, so that I can follow the work.`,
    `When it is ready, open a pull request with "Closes #${card.number}" in its description. Don't merge it.`,
    askHow(who),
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
  const on = live(card);
  // One that was only heard lately isn't said to be at work.
  const busy = on.length ? (several ? `${going} are at work` : doing(card, on[0])) : `${going} ${several ? "were" : "was"} heard lately`;
  const will = (job: RoostJob) => both(chosen(board, card.id, job).hands);
  const pull = card.pulls[0];
  const steps: Step[] = [];
  if (card.kind === "issue" || card.kind === "own") {
    steps.push({ text: card.kind === "own" ? "You wrote it down" : `Issue ${card.number} is open`, at: reached > 0 ? "done" : "now" });
    steps.push({ text: card.column === "ready" ? "You want it next" : "You say start", at: at(1), gate: true });
  }
  steps.push({ text: card.column === "working" ? (going ? stuck ? `${going} wait${several ? "" : "s"} for you` : busy : pushed(card) ? "Its branch is on GitHub, without a pull request yet" : pull?.asks ? pull.detail : "Its pull request is a draft") : reached > 2 ? "The work is done" : will("build") ? `${will("build")} will build it` : "Somebody builds it", at: at(2) });
  if (reached > 3) steps.push({ text: "Checking is over", at: "done" });
  else {
    const checker = card.work.find((w) => w.stage !== "unheard" && ["test", "review"].includes(jobOf(card, w) ?? ""));
    if (card.column === "checking" && pull) steps.push({ text: `Pull request ${pull.number}: ${pull.asks ? pull.detail : pull.detail.replace(/^./, (c) => c.toLowerCase())}`, at: checker ? "done" : "now" });
    for (const job of ["test", "review"] as const) {
      const p = pull && proof(pull, job);
      const good = !!p && p.current && p.pass;
      if (checker && jobOf(card, checker) === job) {
        steps.push({ text: checker.stage === "waiting" ? `${birdName(checker)} waits for you, to go on ${job}ing` : `${doing(card, checker)} it`, at: "now" });
        continue;
      }
      steps.push({ text: good ? (job === "test" ? "Testing went well" : "The review went well") : will(job) ? `${will(job)} will ${job} it` : `Somebody ${job}s it`, at: good ? "done" : "next" });
    }
  }
  steps.push({ text: "You say merge", at: reached > 3 ? "done" : "next", gate: true });
  steps.push({ text: "Done", at: reached === 4 ? "done" : "next" });
  return steps;
}
