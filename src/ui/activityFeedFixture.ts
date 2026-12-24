import type { ActivityFeed, ActivityNeed, ActivityRecord, Job } from "../api";
import { RUNNING_JOBS } from "./activityFixture";

const hour = (n: number) => Date.now() - n * 3_600_000;
const day = (n: number) => Date.now() - n * 86_400_000;

const job = (j: Partial<Job> & Pick<Job, "id" | "kind" | "title">): Job => ({
  detail: "",
  model: null,
  projectId: null,
  chatId: null,
  startedAt: null,
  done: null,
  total: null,
  unit: "steps",
  state: "running",
  terminal: false,
  canStop: true,
  askId: null,
  ...j,
});

export const ACTIVITY_RUNNING: Job[] = [
  job({
    id: "recipe-live",
    kind: "recipe",
    title: "Meeting notes to action items",
    chatId: "pc-notes",
    model: "ollama::qwen3.5:9b",
    detail: "Writing the actions",
    startedAt: hour(0.3),
    done: 2,
    total: 4,
  }),
  job({
    id: "d1",
    kind: "download",
    title: "gpt-oss 20B",
    startedAt: hour(0.1),
    done: 5.2e9,
    total: 12.1e9,
    unit: "bytes",
  }),
  job({
    id: "sleep",
    kind: "sleep",
    title: "Sleep",
    detail: "Reading yesterday's chats",
    startedAt: hour(1.2),
    done: 3,
    total: 8,
  }),
];

export const ACTIVITY_NEEDS: ActivityNeed[] = [
  {
    id: "chat:pc2",
    kind: "chat",
    title: "Fix the flaky upload test",
    detail: "Run npm test",
    chatId: "pc2",
    projectId: null,
    recipeRunId: null,
    action: "allow",
    askId: "call-1",
  },
  {
    id: "recipe:r1",
    kind: "recipe",
    title: "Poetry Assistant",
    detail: "Waiting for you to approve this stage",
    chatId: "pc-poem",
    projectId: null,
    recipeRunId: "r1",
    action: "approve",
    askId: null,
  },
];

const rec = (r: Partial<ActivityRecord> & Pick<ActivityRecord, "id" | "kind" | "title">): ActivityRecord => ({
  detail: "",
  model: "ollama::qwen3.5:9b",
  projectId: null,
  chatId: null,
  startedAt: hour(2),
  endedAt: hour(1.5),
  outcome: "done",
  summary: "Finished",
  reason: "",
  canRetry: false,
  seen: false,
  terminal: false,
  ...r,
});

export const ACTIVITY_DONE: ActivityRecord[] = [
  rec({
    id: "done-1",
    kind: "chat",
    title: "Sowing calendar",
    chatId: "pc6",
    summary: "The beds are listed by week, with what to sow.",
    startedAt: hour(2),
    endedAt: hour(1.6),
  }),
  rec({
    id: "done-2",
    kind: "prove",
    title: "Before and after",
    summary: "Adaptive made no clear difference on this Mac.",
    startedAt: hour(5),
    endedAt: hour(4),
    model: "ollama::qwen4:latest",
  }),
  rec({
    id: "fail-1",
    kind: "download",
    title: "Qwen3 32B",
    outcome: "failed",
    summary: "The disk is full.",
    reason: "The disk is full. Free some space, then try again.",
    canRetry: true,
    model: null,
    startedAt: hour(6),
    endedAt: hour(5.8),
  }),
  rec({
    id: "quit-1",
    kind: "lab",
    title: "Lab: concise vs careful",
    outcome: "interrupted",
    summary: "Stopped when Outrein quit",
    reason: "Stopped when Outrein quit",
    startedAt: day(1) - 3_600_000,
    endedAt: day(1),
  }),
  rec({
    id: "import-1",
    kind: "import",
    title: "Importing chats",
    summary: "18 chats from ChatGPT.",
    model: null,
    startedAt: day(1) - 1_800_000,
    endedAt: day(1) + 600_000,
  }),
];

export const ACTIVITY_FEED: ActivityFeed = {
  running: ACTIVITY_RUNNING,
  needs: ACTIVITY_NEEDS,
  done: ACTIVITY_DONE,
  badge: ACTIVITY_NEEDS.length + ACTIVITY_DONE.filter((d) => !d.seen).length,
};

export const QUIT_JOBS: Job[] = RUNNING_JOBS.filter((j) => j.state !== "waiting").slice(0, 3);
