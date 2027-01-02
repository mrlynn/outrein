/** Roost's board as rows: one for each card, and one for each branch without a card. */
import type { RoostBoard, RoostCard, RoostHand, RoostJob, RoostLoose, RoostPull } from "../api";
import { COLUMNS, KIND_LABEL, chosen, hands, proof, waits, type Column } from "./roostBoard";
import { branchesOf, jobOf, jobState, latest, live, type JobState, type Latest } from "./roostLive";

export interface RowJob {
  state: Pick<JobState, "at" | "label" | "detail">;
  hands: RoostHand[];
  /** They were chosen for it, and haven't begun. */
  meant: boolean;
}

export interface Row {
  key: string;
  /** Null for a branch without a card. */
  card: RoostCard | null;
  /** The page of such a branch on GitHub. */
  link: string | null;
  title: string;
  project: string | null;
  kind: string;
  number: number | null;
  stage: Column | null;
  jobs: Record<RoostJob, RowJob>;
  pull: RoostPull | null;
  /** The newest comes first. */
  branches: string[];
  latest: Latest | null;
}

export type SortKey = "title" | "stage" | "now" | "latest" | "project" | "kind" | RoostJob | "pull" | "branch";
export interface Sort {
  key: SortKey;
  dir: "asc" | "desc";
}

export const HEADS: { key: SortKey; name: string; width: number; first?: Sort["dir"] }[] = [
  { key: "title", name: "Card", width: 250 },
  { key: "stage", name: "Stage", width: 132 },
  { key: "now", name: "Now", width: 290 },
  { key: "latest", name: "Last activity", width: 130, first: "desc" },
  { key: "project", name: "Project", width: 130 },
  { key: "kind", name: "Kind", width: 112 },
  { key: "build", name: "Builds", width: 116 },
  { key: "test", name: "Tests", width: 116 },
  { key: "review", name: "Reviews", width: 116 },
  { key: "pull", name: "Pull request", width: 110, first: "desc" },
  { key: "branch", name: "Branch", width: 210 },
];

const JOBS = ["build", "test", "review"] as const;

/** Who does a job on a card, or else who is meant to. */
function rowJob(board: RoostBoard, card: RoostCard, job: RoostJob, now: number): RowJob {
  const state = jobState(card, job, now);
  const work = card.work.filter((w) => {
    const does = jobOf(card, w);
    return job === "build" ? does !== "test" && does !== "review" : does === job;
  });
  const by = job !== "build" && card.pulls[0] ? proof(card.pulls[0], job)?.by : null;
  const on = hands({ ...card, work, by: job === "build" ? card.by : [] });
  const did = on.length ? on : board.crew.filter((h) => h.key === by);
  const done = card.column === "done";
  return {
    // Nobody looks any more whether a finished card was tested.
    state: done && state.at === "open" && state.label === "Not started" ? { ...state, label: "Not known" } : state,
    hands: did.length || done ? did : chosen(board, card.id, job).hands,
    meant: !did.length,
  };
}

/** The rows of the table, from the same cards and branches that the board shows. */
export function rows(board: RoostBoard, cards: RoostCard[], loose: RoostLoose[], now: number): Row[] {
  return [
    ...cards.map((card): Row => ({
      key: card.id,
      card,
      link: null,
      title: card.title,
      project: card.projectName,
      kind: KIND_LABEL[card.kind],
      number: card.number,
      stage: card.column,
      jobs: { build: rowJob(board, card, "build", now), test: rowJob(board, card, "test", now), review: rowJob(board, card, "review", now) },
      pull: card.pulls[0] ?? null,
      branches: branchesOf(card).map((b) => b.name),
      latest: latest(card, now),
    })),
    ...loose.map((b): Row => {
      const none: RowJob = { state: { at: "open", label: "No pull request", detail: "" }, hands: [], meant: false };
      return {
        key: `${b.repo}:${b.name}`,
        card: null,
        link: `https://github.com/${b.repo}/tree/${b.name.split("/").map(encodeURIComponent).join("/")}`,
        title: b.name,
        project: b.projectName,
        kind: "Branch",
        number: null,
        stage: null,
        jobs: { build: { state: { at: "begun", label: "Begun", detail: "Its branch is on GitHub" }, hands: b.by.map((x) => ({ key: x.source, name: x.app, who: null, app: x.app })), meant: false }, test: none, review: none },
        pull: null,
        branches: [b.name],
        latest: { at: b.at, text: "Last commit", live: false },
      };
    }),
  ];
}

const STATE_ORDER: JobState["at"][] = ["waits", "bad", "live", "unheard", "begun", "open", "done"];

/** What a row is sorted by. Null is what nobody knows, which stays last either way. */
function value(r: Row, key: SortKey): string | number | null {
  switch (key) {
    case "title": return r.title;
    case "stage": return r.stage && COLUMNS.findIndex((c) => c.id === r.stage);
    case "now": return !r.card ? 3 : waits(r.card) ? 0 : live(r.card).length ? 1 : r.card.work.length ? 2 : 3;
    case "latest": return r.latest && (r.latest.live ? Infinity : r.latest.at);
    case "project": return r.project;
    case "kind": return `${r.kind} ${r.number ?? ""}`;
    case "pull": return r.pull && r.pull.number;
    case "branch": return r.branches[0] ?? null;
    default: {
      const job = r.jobs[key as (typeof JOBS)[number]];
      return `${STATE_ORDER.indexOf(job.state.at)} ${job.hands[0]?.name ?? "~"}`;
    }
  }
}

const words = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
const compare = (a: string | number, b: string | number) => (a === b ? 0 : typeof a === "number" && typeof b === "number" ? (a < b ? -1 : 1) : words.compare(String(a), String(b)));

/** What needs the person, the longest wait on top, then what goes on now, then the latest activity. */
function usual(a: Row, b: Row): number {
  const rank = (r: Row) => {
    const w = r.card && waits(r.card);
    return w ? [0, w.since ?? Infinity] : r.latest?.live ? [1, 0] : r.latest ? [2, -r.latest.at] : [3, 0];
  };
  const [x, y] = [rank(a), rank(b)];
  return compare(x[0], y[0]) || compare(x[1], y[1]);
}

/** Sorted by a column, or without one, by what needs the person. */
export function sorted(all: Row[], sort: Sort | null): Row[] {
  const start = [...all].sort(usual);
  if (!sort) return start;
  const keyed = start.map((row) => ({ row, v: value(row, sort.key) }));
  keyed.sort((a, b) => {
    if (a.v === null || b.v === null) return a.v === b.v ? 0 : a.v === null ? 1 : -1;
    return sort.dir === "asc" ? compare(a.v, b.v) : compare(b.v, a.v);
  });
  return keyed.map((k) => k.row);
}

/** What a click on a column's name does: its usual direction first, then the other one. */
export function nextSort(sort: Sort | null, key: SortKey): Sort {
  const first = HEADS.find((h) => h.key === key)?.first ?? "asc";
  if (sort?.key !== key) return { key, dir: first };
  return { key, dir: sort.dir === "asc" ? "desc" : "asc" };
}

export function sortLine(sort: Sort | null): string {
  if (!sort) return "What needs you comes first, then the latest activity.";
  const name = HEADS.find((h) => h.key === sort.key)!.name.toLowerCase();
  return `Sorted by ${name}, ${sort.key === "latest" ? (sort.dir === "desc" ? "newest first" : "oldest first") : sort.dir === "asc" ? "ascending" : "descending"}.`;
}
