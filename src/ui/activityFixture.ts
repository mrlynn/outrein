/** A busy moment, for the preview and the tests. */
import type { ActivityNow, Job } from "../api";

const min = (n: number) => Date.now() - n * 60_000;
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

export const RUNNING_JOBS: Job[] = [
  job({ id: "chat:pc2", kind: "chat", title: "Fix the flaky upload test", chatId: "pc2", model: "ollama::qwen4:latest", state: "waiting", detail: "Run npm test", startedAt: min(3) }),
  job({ id: "ratchet", kind: "ratchet", title: "Ratchet on Garden", projectId: "pp1", detail: "Rename a function everywhere", startedAt: min(74), done: 6, total: 24 }),
  job({ id: "k1", kind: "kits", title: "Job kit: Writing and communication", detail: "Shorten a long update", model: "ollama::qwen3.5:9b", startedAt: min(18), done: 12, total: 36, terminal: true }),
  job({ id: "d1", kind: "download", title: "gpt-oss 20B", startedAt: min(6), done: 5.2e9, total: 12.1e9, unit: "bytes" }),
  job({ id: "p1", kind: "project", title: "Answering in Reading list", projectId: "pp2", model: "ollama::qwen4:latest", startedAt: min(0), canStop: false }),
];

export const RUNNING_LOADED: ActivityNow["loaded"] = [{ name: "qwen4:latest", bytes: 24.1e9 }];
