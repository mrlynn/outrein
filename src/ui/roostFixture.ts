import type { RoostBoard, RoostCard, RoostCopy, RoostHand, RoostPlan, RoostPull, RoostTool, RoostWork } from "../api";
import { ASSISTANTS } from "../assistants-fixture";

/** An afternoon, so that the preview and the tests have the same day every time. */
export const ROOST_NOW = new Date(2026, 11, 31, 14, 20).getTime();
const at = (h: number, m = 0) => new Date(2026, 11, 31, h, m).getTime();

const who = (id: string) => {
  const { name, icon, look } = ASSISTANTS.find((a) => a.id === id)!;
  return { id, name, icon, look };
};

const GARDEN = { projectId: "p1", projectName: "Seed catalog" };
const LETTER = { projectId: "p2", projectName: "Newsletter" };
const SITE = { projectId: "p3", projectName: "Site refresh" };

const work = (w: Partial<RoostWork> & Pick<RoostWork, "id" | "title" | "stage">): RoostWork => ({
  source: "outrein",
  app: null,
  who: null,
  kind: "chat",
  detail: "",
  step: null,
  projectId: null,
  projectName: null,
  chatId: `chat-${w.id}`,
  startedAt: null,
  since: null,
  endedAt: null,
  action: null,
  askId: null,
  ask: null,
  recipeRunId: null,
  terminal: false,
  session: null,
  link: null,
  ...w,
});

const claude = (w: Parameters<typeof work>[0]) => work({ source: "claude-code", app: "Claude Code", kind: "outside", chatId: null, session: w.id, ...w });

const codex = (w: Parameters<typeof work>[0]) => claude({ source: "codex", app: "Codex", ...w });

const tool = (id: string, name: string, choice: RoostTool["choice"]): RoostTool => ({ id, name, found: true, choice, plugin: !!choice, heard: !!choice, last: choice ? at(14, 11) : null, reports: false, alerts: id !== "github", answers: null });
export const ROOST_TOOLS = [tool("claude-code", "Claude Code", "on"), tool("codex", "Codex", "on"), tool("github", "GitHub", "on")];
/** Claude Code, once its commands can be answered in Roost. */
export const ROOST_TOOLS_ANSWERS = ROOST_TOOLS.map((t) => (t.id === "claude-code" ? { ...t, answers: true } : t.id === "codex" ? { ...t, answers: false } : t));
/** One of each: shown, not asked yet, not here, and one that joined by itself. */
export const ROOST_TOOLS_MIXED: RoostTool[] = [
  tool("claude-code", "Claude Code", "on"),
  tool("codex", "Codex", ""),
  { ...tool("github", "GitHub", ""), found: false },
  { ...tool("robin", "Robin", "off"), reports: true },
];
export const ROOST_TOOLS_NEW = [tool("claude-code", "Claude Code", ""), tool("codex", "Codex", ""), tool("github", "GitHub", "")];

const pull = (w: Parameters<typeof work>[0]) =>
  work({ source: "github", app: "GitHub", kind: "pullRequest", chatId: null, action: "link", link: `https://github.com/you/repo/pull/${w.id}`, ...w });

/** A command of Claude Code's that can be answered in Roost. */
export const ROOST_ASK: RoostWork = claude({
  id: "c1", title: "Session in seed-catalog", detail: "Run npm run migrate -- --dry-run", stage: "waiting", ...GARDEN, startedAt: at(12, 40), since: at(14, 2), action: "goTo",
  ask: { id: "q1", command: "npm run migrate -- --dry-run &&\n  git diff --stat", folder: "/Users/you/code/seed-catalog", reason: "Check what the migration would change", outside: false, remember: false },
});

/** One whose exact command can also be remembered as "Always allow". */
export const ROOST_ASK_REMEMBER: RoostWork = claude({
  id: "c2", title: "Session in seed-catalog", detail: "Run npm test", stage: "waiting", ...GARDEN, startedAt: at(12, 40), since: at(14, 2), action: "goTo",
  ask: { id: "q2", command: "npm test", folder: "/Users/you/code/seed-catalog", reason: "Check the change", outside: false, remember: true },
});

/** One of Codex's, in work that was started from a card. */
export const ROOST_ASK_CODEX: RoostWork = {
  ...ROOST_ASK, id: "x9", source: "codex", app: "Codex", title: "Faster search", detail: "Run git push", since: at(14, 5),
  ask: { id: "q9", command: "/bin/zsh -lc 'git push -u origin roost/faster-search'", folder: "/Users/you/code/seed-catalog-copies/faster-search", reason: "May I push the branch?", outside: true, remember: false },
};

/** The same day with Claude Code, Codex and GitHub shown. */
export const ROOST_OUTSIDE: RoostWork[] = [
  claude({ id: "c1", title: "Session in seed-catalog", detail: "Run npm run migrate -- --dry-run", stage: "waiting", ...GARDEN, startedAt: at(12, 40), since: at(14, 2), action: "goTo" }),
  claude({ id: "c2", title: "Tidy the parser", stage: "working", step: { text: "Editing parser.rs", at: ROOST_NOW - 12_000 }, projectName: "weather-station", startedAt: at(13, 30), action: "goTo" }),
  claude({ id: "c3", title: "Session in weather-station", stage: "finished", projectName: "weather-station", startedAt: at(9, 5), endedAt: at(11, 20) }),
  codex({ id: "x1", title: "Session in site", detail: "Change header.css, logo.svg", stage: "waiting", ...SITE, startedAt: at(13, 45), since: at(14, 11), action: "goTo" }),
  codex({ id: "x2", title: "Compare rain sensors", stage: "unheard", projectName: "weather-station", startedAt: at(11, 45), endedAt: at(12, 30) }),
  pull({ id: "g1", title: "Search answers in 40 ms", detail: "Its checks passed. It is ready for a review", stage: "waiting", ...GARDEN, since: at(9, 58) }),
  pull({ id: "g2", title: "Bigger photos", detail: "Its checks are running", stage: "working", ...SITE, startedAt: at(14, 8) }),
];

export const ROOST_WORK: RoostWork[] = [
  work({ id: "w1", title: "Spring letter", detail: "Write to spring-letter.md", stage: "waiting", who: who("wren"), ...LETTER, startedAt: at(13, 24), since: at(14, 15), action: "allow", askId: "call-2" }),
  work({ id: "w2", title: "New database layout", detail: "Run npm run migrate", stage: "waiting", ...GARDEN, startedAt: at(11), since: at(13, 38), action: "allow", askId: "call-1" }),
  work({ id: "dreams", kind: "sleep", title: "Dream Journal", detail: "3 memory changes to review", stage: "waiting", chatId: null, action: "open" }),
  work({ id: "r1", title: "Page speed", detail: "Reading the build log", stage: "working", kind: "goal", ...SITE, startedAt: at(13, 10) }),
  work({ id: "r2", title: "gpt-oss 20B", kind: "download", stage: "working", chatId: null, startedAt: at(13, 50) }),
  work({ id: "f1", title: "Faster search", detail: "Search answers in 40 ms.", stage: "finished", ...GARDEN, startedAt: at(8, 10), endedAt: at(9, 40) }),
  work({ id: "f2", title: "Search tests", detail: "Three edge cases to fix.", stage: "finished", who: who("rook"), ...GARDEN, startedAt: at(9, 50), endedAt: at(10, 40) }),
  work({ id: "f3", title: "What eats aphids?", stage: "finished", who: who("scout"), startedAt: at(10, 5), endedAt: at(10, 25) }),
  work({ id: "f4", title: "Photo gallery", detail: "It ran out of context.", stage: "failed", ...SITE, startedAt: at(11, 40), endedAt: at(12, 35) }),
];

const card = (c: Partial<RoostCard> & Pick<RoostCard, "id" | "column" | "title">): RoostCard => {
  const number = c.number === undefined ? Number(c.id.split("#")[1]) : c.number;
  return { kind: "issue", note: "", mine: true, started: null, number, link: number === null || c.kind === "own" ? null : `https://github.com/you/repo/issues/${number}`, projectId: null, projectName: null, pulls: [], branches: [], work: [], by: [], repo: c.kind !== "own" ? "you/repo" : c.projectId ? "you/seeds" : null, handed: null, ...c };
};
const CLAUDE = { source: "claude-code", app: "Claude Code" };
const CODEX = { source: "codex", app: "Codex" };
const change = (number: number, detail: string, since: number | null = null, more: Partial<RoostPull> = {}): RoostPull => ({ number, mine: true, link: `https://github.com/you/repo/pull/${number}`, detail, waiting: since !== null, since, commit: "4c1d2e3f5a6b", branch: `work-${number}`, pushed: at(9, 30), proofs: [], rounds: 0, look: [], asks: null, ...more });
const found = (id: string) => [...ROOST_WORK, ...ROOST_OUTSIDE].find((w) => w.id === id)!;

const app = (key: string, name: string): RoostHand => ({ key, name, who: null, app: name });
const CREW: RoostHand[] = [
  { key: "outrein", name: "Outrein", who: null, app: null },
  { key: "outrein:wren", name: "Wren", who: who("wren"), app: null },
  app("claude-code", "Claude Code"),
  app("codex", "Codex"),
  app("cursor", "Cursor"),
  app("copilot", "Copilot"),
  app("grok-bot", "Grok Bot"),
];

const FOUND: Partial<RoostPull> = {
  rounds: 1,
  proofs: [
    { job: "test", pass: true, current: true, by: "codex", at: at(9, 40), link: "https://github.com/you/repo/pull/41#issuecomment-1", lines: ["Searched 2,000 plants: answers in 40 ms, 900 ms before", "Searched for é, for nothing and for 300 letters: no errors", "Not tried: a library on a network disk"] },
    { job: "review", pass: false, current: true, by: "grok-bot", at: at(9, 58), link: "https://github.com/you/repo/pull/41#issuecomment-2", lines: ["The index isn't updated when a plant is renamed", "The test for an empty search was removed"] },
  ],
  look: ["It deletes tests", "It changes the layout of the database"],
};

export const ROOST_COPIES: RoostCopy[] = [
  { job: "test", folder: "~/Library/Application Support/com.outrein.app/worktrees/seeds-test-pull-41-4c1d2e3", branch: "outrein/test-pull-41-4c1d2e3", unsaved: null },
  { job: "build", folder: "~/Library/Application Support/com.outrein.app/worktrees/site-roost-2-print-view", branch: "outrein/roost-2-print-view", unsaved: "2 files there aren't committed." },
];

export const ROOST_PLAN: RoostPlan = {
  card: "roost-3",
  tool: "claude-code",
  job: "build",
  commit: "",
  name: "roost-3 Share a garden plan by link",
  text: "Please work on card roost-3: Share a garden plan by link\n\nAnyone with the link can look, and nobody can change it.\nIt has to print on one sheet.\n\nYou are in a separate copy of the project, on a branch of its own. Stay in this folder and on this branch.\n\nWhen it is ready, commit it, push this branch and open a pull request. Don't merge it.",
  folder: "/Users/you/code/site",
  branch: "outrein/roost-3-share-a-garden-plan",
  base: "origin/main",
  copy: null,
};

export const ROOST_PLAN_CODEX: RoostPlan = { ...ROOST_PLAN, tool: "codex", branch: `${ROOST_PLAN.branch}-codex` };

/** The same day as cards. */
export const ROOST_BOARD: RoostBoard = {
  github: "on",
  crew: CREW,
  choices: [
    { card: "", job: "build", who: ["claude-code", "codex"] },
    { card: "", job: "test", who: ["codex"] },
    { card: "", job: "review", who: ["grok-bot"] },
    { card: "you/seeds#33", job: "build", who: ["codex"] },
    { card: "you/seeds#33", job: "test", who: ["claude-code"] },
  ],
  canStart: ["claude-code"],
  canHand: [],
  branches: [],
  projects: [
    { id: GARDEN.projectId, name: GARDEN.projectName, hidden: false },
    { id: SITE.projectId, name: SITE.projectName, hidden: false },
  ],
  cards: [
    card({ id: "you/seeds#32", column: "ideas", title: "Sowing calendar", ...GARDEN }),
    card({ id: "roost-3", number: 3, kind: "own", column: "ideas", title: "Share a garden plan by link", note: "Anyone with the link can look, and nobody can change it.\nIt has to print on one sheet.", ...SITE }),
    card({ id: "you/weather#7", column: "ideas", title: "Frost warning the evening before", projectName: "weather-station" }),
    card({ id: "you/seeds#33", column: "ready", title: "Print labels for seed packets", ...GARDEN }),
    card({ id: "you/site#14", column: "ready", title: "Page for old letters", ...SITE }),
    card({ id: "you/seeds#31", column: "working", title: "New database layout", ...GARDEN, work: [found("c1")] }),
    card({ id: "w1", column: "working", kind: "session", number: null, title: "Spring letter", ...LETTER, work: [found("w1")] }),
    card({ id: "you/weather#5", column: "working", title: "Tidy the parser", projectName: "weather-station", work: [found("c2")], pulls: [change(9, "It is a draft")], by: [CODEX] }),
    card({ id: "you/seeds#28", column: "checking", title: "Faster search", ...GARDEN, pulls: [change(41, "The review found problems. Send it back to be fixed", at(9, 58), FOUND)], by: [CLAUDE] }),
    card({ id: "you/site#88", column: "checking", kind: "pullRequest", title: "Bigger photos", ...SITE, pulls: [change(88, "Its checks are running")], by: [CLAUDE, CODEX] }),
    card({ id: "you/seeds#25", column: "done", title: "Search ignores accents", ...GARDEN, by: [CLAUDE] }),
    card({ id: "you/site#85", column: "done", kind: "pullRequest", title: "Smaller fonts", ...SITE, by: [CODEX] }),
  ],
};

/** The same board, with Codex chosen to build the card that isn't begun. */
export const ROOST_BOARD_BOTH: RoostBoard = {
  ...ROOST_BOARD,
  canStart: ["claude-code", "codex"],
  choices: [...ROOST_BOARD.choices, { card: "roost-3", job: "build", who: ["codex"] }],
};

/** An assistant in the cloud has pushed a branch, and nothing else yet. */
export const ROOST_BOARD_PUSHED: RoostBoard = {
  ...ROOST_BOARD,
  cards: [
    card({ id: "you/seeds#36", column: "working", title: "Warn when seeds get old", ...GARDEN, branches: [{ repo: "you/seeds", base: "main", name: "claude/36-warn-when-seeds-get-old", at: at(13, 50) }], by: [CLAUDE] }),
    ...ROOST_BOARD.cards,
  ],
};

/** An assistant in the cloud waits for an answer, which its pull request says. */
export const ROOST_BOARD_ASKS: RoostBoard = {
  ...ROOST_BOARD,
  cards: [
    card({
      id: "you/seeds#36",
      column: "working",
      title: "Warn when seeds get old",
      ...GARDEN,
      pulls: [change(44, "Claude waits for your answer", at(13, 50), { asks: { text: "Should it warn a year before the date on the packet, or on the day itself?", link: "https://github.com/you/repo/pull/44#issuecomment-1" } })],
      by: [CLAUDE],
    }),
    ...ROOST_BOARD.cards,
  ],
};

/** Too long for a card, so it starts folded there. */
export const ROOST_ASK_LONG: RoostWork = {
  ...ROOST_ASK, id: "c8", title: "Seed list opens slowly", since: at(14, 12),
  ask: {
    id: "q8",
    command: 'cd /Users/you/code/seed-catalog && npm run build\necho "--- size before ---"\nls -la dist/assets\necho "--- slow queries ---"\nsqlite3 dev.db "explain query plan select * from seeds where name like \'%bean%\'"\necho "--- index ---"\nsqlite3 dev.db "create index if not exists seeds_name on seeds (name)"\nnpm run bench -- --only seed-list\necho "--- clean up ---"\nnpm run clean -- --keep-latest 3\nrm -rf dist/old',
    folder: "/Users/you/code/seed-catalog",
    reason: "Measure the seed list with an index",
    outside: false,
    remember: false,
  },
};

/** Commands that wait for a yes or a no, on their cards. */
export const ROOST_BOARD_ANSWER: RoostBoard = {
  ...ROOST_BOARD,
  cards: [
    ...ROOST_BOARD.cards.map((c) => (c.id === "you/seeds#31" ? { ...c, work: [ROOST_ASK] } : c)),
    card({ id: "you/seeds#38", column: "working", title: "Seed list opens slowly", ...GARDEN, work: [ROOST_ASK_LONG], started: null }),
    card({ id: "you/seeds#39", column: "checking", title: "Sort by sowing date", ...GARDEN, work: [ROOST_ASK_CODEX], by: [CODEX] }),
  ],
};

/** Cards can go to the cloud, and one went. */
export const ROOST_BOARD_HANDED: RoostBoard = {
  ...ROOST_BOARD,
  canHand: ["claude", "chatgpt", "grok-bot"],
  cards: [card({ id: "you/seeds#37", column: "ready", title: "Sort by sowing date", ...GARDEN, handed: { to: "claude", at: at(14, 5) } }), ...ROOST_BOARD.cards],
};

const begun = (job: "build" | "test" | "review", session: string, branch: string) => ({ tool: "claude-code" as const, job, session, folder: "/Users/you/code/copies/seeds", branch, running: true });

/** Work that goes on now, in every shape the board can tell apart. */
export const ROOST_BOARD_LIVE: RoostBoard = {
  ...ROOST_BOARD,
  branches: [
    { repo: "you/seeds", base: "main", name: "codex/try-a-faster-index", at: at(13, 58), by: [CODEX], projectName: GARDEN.projectName },
    { repo: "you/site", base: "main", name: "darker-footer", at: at(8, 20), by: [], projectName: SITE.projectName },
  ],
  cards: [
    ...ROOST_BOARD.cards.filter((c) => c.column !== "working" && c.id !== "you/site#88"),
    card({ id: "you/seeds#31", column: "working", title: "New database layout", ...GARDEN, work: [found("c1")] }),
    card({ id: "you/seeds#40", column: "working", title: "Draft that nobody is on", ...GARDEN, pulls: [change(52, "It is a draft", null, { branch: "claude/40-idle-draft", pushed: at(14, 20) - 3 * 24 * 3_600_000 })], by: [CLAUDE] }),
    card({
      id: "you/seeds#41", column: "working", title: "Search by sowing month", ...GARDEN, started: begun("build", "s41", "outrein/41-search-by-sowing-month"),
      work: [claude({ id: "l1", session: "s41-full", title: "Search by sowing month", stage: "working", step: { text: "Editing search.rs", at: ROOST_NOW - 4_000 }, ...GARDEN, startedAt: at(13, 52), action: "goTo", branch: "outrein/41-search-by-sowing-month" })],
    }),
    card({ id: "you/weather#5", column: "working", title: "Tidy the parser", projectName: "weather-station", work: [codex({ id: "l2", title: "Tidy the parser", stage: "unheard", startedAt: at(13, 40), endedAt: at(14, 14), branch: "codex/5-tidy-the-parser" })], by: [CODEX] }),
    card({
      id: "you/site#88", column: "checking", kind: "pullRequest", title: "Bigger photos", ...SITE, pulls: [change(88, "Its checks are running", null, { branch: "claude/bigger-photos", pushed: at(14, 1) })], by: [CLAUDE], started: begun("test", "s88", "outrein/test-pull-88-4c1d2e3"),
      work: [claude({ id: "l3", session: "s88-full", title: "Bigger photos", stage: "working", step: { text: "Running a command", at: ROOST_NOW - 31_000 }, ...SITE, startedAt: at(14, 9), action: "goTo", branch: "outrein/test-pull-88-4c1d2e3" })],
    }),
  ],
};

/** The same work, with a command that can be answered in its row. */
export const ROOST_BOARD_TABLE: RoostBoard = {
  ...ROOST_BOARD_LIVE,
  cards: ROOST_BOARD_LIVE.cards.map((c) => (c.id === "you/seeds#31" ? { ...c, work: [{ ...ROOST_ASK, branch: "31-new-database-layout" }] } : c)),
};

/** Several hundred cards. */
export const ROOST_BOARD_MANY: RoostBoard = {
  ...ROOST_BOARD_TABLE,
  cards: [
    ...ROOST_BOARD_TABLE.cards,
    ...Array.from({ length: 400 }, (_, i) => {
      const from = ROOST_BOARD_TABLE.cards.filter((c) => c.number !== null && !c.work.length)[i % 8];
      return { ...from, id: `you/seeds#${500 + i}`, number: 500 + i, title: `${from.title}, part ${i + 1}` };
    }),
  ],
};
