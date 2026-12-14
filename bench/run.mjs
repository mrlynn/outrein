#!/usr/bin/env node
// Everyday-task benchmark for the agent loop. Each task in bench/tasks is a
// small project (fixture/), a prompt (task.json) and a check (check.mjs) that
// decides pass or fail from the files the agent left behind and its answer.
//
// Every run gets a fresh copy of the fixture and goes through the app's own
// headless runner, so it exercises the same agent loop, tools, context
// window and summarizing as the app. See docs/bench.md.

import { spawn, spawnSync } from "node:child_process";
import {
  cpSync,
  createWriteStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";

const HERE = import.meta.dirname;
const TASKS = join(HERE, "tasks");

const HELP = `Usage: node bench/run.mjs [options]

  -m, --model KEY     Model to run (repeatable). "qwen4:latest" means ollama::qwen4:latest.
  -t, --task ID       Only these tasks (repeatable; a prefix such as 03 works).
  -r, --repeat N      Runs per task and model (default 1).
      --bin PATH      The OpenHarness binary (default $OPENHARNESS_BIN, then "openharness").
      --data-dir DIR  App data folder for the runs (default: a fresh one per invocation,
                      so Settings are the defaults and your chats stay clean).
      --out DIR       Where to write results.json and results.md
                      (default bench/results/<date>-<time>).
      --baseline FILE A results.json from an earlier run. Tasks that passed there and
                      fail now are listed as regressions, and the exit code is 3.
      --keep          Keep each run's workspace instead of deleting it.
      --self-test     Check the checks: each must fail on the bare fixture and pass on
                      the reference solution. Needs no model.
  -h, --help
`;

const { values: opts } = parseArgs({
  options: {
    model: { type: "string", short: "m", multiple: true, default: [] },
    task: { type: "string", short: "t", multiple: true, default: [] },
    repeat: { type: "string", short: "r", default: "1" },
    bin: { type: "string", default: process.env.OPENHARNESS_BIN || "openharness" },
    "data-dir": { type: "string" },
    out: { type: "string" },
    baseline: { type: "string" },
    keep: { type: "boolean", default: false },
    "self-test": { type: "boolean", default: false },
    help: { type: "boolean", short: "h", default: false },
  },
});

if (opts.help) {
  console.log(HELP);
  process.exit(0);
}

function loadTasks() {
  return readdirSync(TASKS)
    .filter((id) => existsSync(join(TASKS, id, "task.json")))
    .sort()
    .filter((id) => opts.task.length === 0 || opts.task.some((t) => id === t || id.startsWith(t)))
    .map((id) => ({ id, dir: join(TASKS, id), ...JSON.parse(readFileSync(join(TASKS, id, "task.json"), "utf8")) }));
}

function freshWorkspace(task) {
  const ws = realpathSync(mkdtempSync(join(tmpdir(), `oh-bench-${task.id}-`)));
  cpSync(join(task.dir, "fixture"), ws, { recursive: true });
  return ws;
}

function check(task, workspace, answer) {
  const answerFile = join(workspace, "..", `${workspace.split("/").pop()}.answer.txt`);
  writeFileSync(answerFile, answer ?? "");
  const out = spawnSync("node", [join(task.dir, "check.mjs"), workspace, answerFile], {
    encoding: "utf8",
    timeout: 300_000,
  });
  rmSync(answerFile, { force: true });
  return { pass: out.status === 0, output: `${out.stdout ?? ""}${out.stderr ?? ""}`.trim() };
}

function applySolution(task, workspace) {
  if (existsSync(join(task.dir, "solution"))) {
    cpSync(join(task.dir, "solution"), workspace, { recursive: true });
  }
  if (existsSync(join(task.dir, "solution.sh"))) {
    spawnSync("bash", [join(task.dir, "solution.sh")], { cwd: workspace, stdio: "inherit" });
  }
  const answer = join(task.dir, "solution-answer.txt");
  return existsSync(answer) ? readFileSync(answer, "utf8") : "";
}

function selfTest(tasks) {
  let ok = true;
  for (const task of tasks) {
    const bare = freshWorkspace(task);
    const before = check(task, bare, "");
    const solved = freshWorkspace(task);
    const after = check(task, solved, applySolution(task, solved));
    const good = !before.pass && after.pass;
    ok &&= good;
    console.log(`${good ? "ok  " : "BAD "} ${task.id}  fixture ${before.pass ? "passes (should fail)" : "fails"}, solution ${after.pass ? "passes" : "fails (should pass)"}`);
    if (!after.pass) console.log(after.output.replace(/^/gm, "      "));
    rmSync(bare, { recursive: true, force: true });
    rmSync(solved, { recursive: true, force: true });
  }
  process.exit(ok ? 0 : 1);
}

function modelKey(name) {
  return name.includes("::") ? name : `ollama::${name}`;
}

/** Runs one task through `openharness run` and resolves with its result line. */
function runAgent(task, model, workspace, dataDir, logFile) {
  const steps = task.maxSteps ?? 30;
  const timeout = task.timeoutSecs ?? 600;
  const args = [
    "--data-dir", dataDir,
    "--jsonl",
    "run",
    "-m", model,
    "-w", workspace,
    "--ask", "allow",
    "--memory", "off",
    "--skills", "off",
    "--subagents", "off",
    "--web-search", "off",
    "--image-gen", "off",
    "--no-mcp",
    "--max-steps", String(steps),
    "--timeout", String(timeout),
    task.prompt,
  ];
  return new Promise((done) => {
    const started = Date.now();
    const child = spawn(opts.bin, args, { stdio: ["ignore", "pipe", "pipe"] });
    const log = createWriteStream(logFile);
    let last = "";
    let pending = "";
    child.stdout.on("data", (chunk) => {
      log.write(chunk);
      pending += chunk;
      const lines = pending.split("\n");
      pending = lines.pop();
      for (const line of lines) if (line.includes('"type":"result"')) last = line;
    });
    child.stderr.on("data", (chunk) => log.write(chunk));
    // The run stops itself at --timeout; this is a backstop for a hang.
    const killer = setTimeout(() => child.kill("SIGKILL"), (timeout + 180) * 1000);
    child.on("error", (err) => {
      clearTimeout(killer);
      log.end();
      done({ exitCode: null, wallSeconds: 0, result: { ok: false, error: `could not start ${opts.bin}: ${err.message}` } });
    });
    child.on("close", (code) => {
      clearTimeout(killer);
      if (pending.includes('"type":"result"')) last = pending;
      log.end();
      let result;
      try {
        result = JSON.parse(last);
      } catch {
        result = { ok: false, error: code === null ? "killed after hanging" : "no result line" };
      }
      done({ exitCode: code, wallSeconds: (Date.now() - started) / 1000, result });
    });
  });
}

function fmtSeconds(s) {
  if (s == null) return "–";
  if (s < 60) return `${Math.round(s)}s`;
  return `${Math.floor(s / 60)}m${String(Math.round(s % 60)).padStart(2, "0")}s`;
}

function fmtTokens(n) {
  if (!n) return "0";
  return n >= 1000 ? `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}k` : String(n);
}

function outcome(r) {
  if (r.pass) return "pass";
  if (r.error) return "error";
  if (r.timedOut) return "timeout";
  if (r.looping) return "loop stop";
  if (r.stepLimit) return "step limit";
  return "fail";
}

function markdown(results, models, tasks, meta) {
  const lines = [];
  lines.push(`# Bench results`, "");
  lines.push(`${meta.date} · ${meta.host} · ${meta.bin}${meta.commit ? ` @ ${meta.commit}` : ""}`, "");
  lines.push(`| Task | ${models.join(" | ")} |`);
  lines.push(`| --- | ${models.map(() => "---").join(" | ")} |`);
  for (const task of tasks) {
    const cells = models.map((m) => {
      const runs = results.filter((r) => r.task === task.id && r.model === m);
      const passed = runs.filter((r) => r.pass).length;
      const mark = runs.length > 1 ? `${passed}/${runs.length}` : passed ? "✅" : `❌ ${outcome(runs[0])}`;
      const avg = (f) => runs.reduce((s, r) => s + (f(r) ?? 0), 0) / runs.length;
      return `${mark} · ${fmtSeconds(avg((r) => r.seconds))} · ${Math.round(avg((r) => r.modelSteps))} steps · ${fmtTokens(Math.round(avg((r) => r.promptTokens + r.replyTokens)))} tok`;
    });
    lines.push(`| ${task.id} ${task.title} | ${cells.join(" | ")} |`);
  }
  const totals = models.map((m) => {
    const runs = results.filter((r) => r.model === m);
    const passed = runs.filter((r) => r.pass).length;
    const secs = runs.reduce((s, r) => s + (r.seconds ?? 0), 0);
    return `**${passed}/${runs.length}** · ${fmtSeconds(secs)}`;
  });
  lines.push(`| **Total** | ${totals.join(" | ")} |`, "");
  lines.push("Each cell: result · time · model steps · prompt + reply tokens.", "");
  lines.push("## Runs", "");
  lines.push("| Task | Model | Result | Time | Steps | Tool calls (failed) | Prompt tok | Reply tok | Tok/s |");
  lines.push("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
  for (const r of results) {
    lines.push(
      `| ${r.task} | ${r.model} | ${outcome(r)} | ${fmtSeconds(r.seconds)} | ${r.modelSteps} | ${r.toolCalls} (${r.failedToolCalls}) | ${fmtTokens(r.promptTokens)} | ${fmtTokens(r.replyTokens)} | ${r.tokensPerSecond?.toFixed(1) ?? "–"} |`,
    );
  }
  const failures = results.filter((r) => !r.pass);
  if (failures.length) {
    lines.push("", "## Why runs failed", "");
    for (const r of failures) {
      lines.push(`**${r.task} · ${r.model}** (${outcome(r)})`, "", "```", (r.error || r.check || "").slice(0, 1500), "```", "");
    }
  }
  return lines.join("\n") + "\n";
}

async function main() {
  const tasks = loadTasks();
  if (tasks.length === 0) {
    console.error("no tasks match");
    process.exit(2);
  }
  if (opts["self-test"]) selfTest(tasks);
  if (opts.model.length === 0) {
    console.error("pass at least one --model (or --self-test)\n\n" + HELP);
    process.exit(2);
  }
  const models = opts.model.map(modelKey);
  const repeat = Math.max(1, Number.parseInt(opts.repeat, 10) || 1);
  const stamp = new Date().toISOString().replace(/[:T]/g, "-").slice(0, 16);
  const out = resolve(opts.out ?? join(HERE, "results", stamp));
  mkdirSync(join(out, "logs"), { recursive: true });
  const dataDir = opts["data-dir"] ? resolve(opts["data-dir"]) : mkdtempSync(join(tmpdir(), "oh-bench-data-"));
  const commit = spawnSync("git", ["rev-parse", "--short", "HEAD"], { cwd: HERE, encoding: "utf8" }).stdout?.trim();
  const host = spawnSync("hostname", [], { encoding: "utf8" }).stdout?.trim() || "unknown host";
  const meta = { date: new Date().toISOString(), host, bin: opts.bin, commit, dataDir };

  const results = [];
  const total = tasks.length * models.length * repeat;
  let n = 0;
  for (const model of models) {
    for (const task of tasks) {
      for (let i = 0; i < repeat; i++) {
        n += 1;
        process.stderr.write(`[${n}/${total}] ${task.id} · ${model} … `);
        const workspace = freshWorkspace(task);
        const logFile = join(out, "logs", `${task.id}--${model.replace(/[^\w.-]+/g, "_")}--${i + 1}.jsonl`);
        const run = await runAgent(task, model, workspace, dataDir, logFile);
        const res = run.result.result ?? {};
        const calls = res.toolCalls ?? [];
        const verdict = run.result.ok ? check(task, workspace, res.answer) : { pass: false, output: "" };
        const row = {
          task: task.id,
          kind: task.kind,
          model,
          attempt: i + 1,
          pass: verdict.pass,
          check: verdict.output,
          error: run.result.ok ? undefined : run.result.error,
          exitCode: run.exitCode,
          seconds: res.seconds ?? run.wallSeconds,
          modelSteps: res.usage?.modelSteps ?? 0,
          promptTokens: res.usage?.promptTokens ?? 0,
          replyTokens: res.usage?.replyTokens ?? 0,
          toolCalls: calls.length,
          failedToolCalls: calls.filter((c) => !c.ok).length,
          stepLimit: res.stepLimit ?? null,
          looping: res.looping ?? false,
          timedOut: res.timedOut ?? false,
          tokensPerSecond: res.tokensPerSecond ?? null,
          conversationId: res.conversationId,
          answer: (res.answer ?? "").slice(0, 2000),
          workspace: opts.keep ? workspace : undefined,
        };
        results.push(row);
        if (!opts.keep) rmSync(workspace, { recursive: true, force: true });
        process.stderr.write(`${outcome(row)} in ${fmtSeconds(row.seconds)}, ${row.modelSteps} steps\n`);
        writeFileSync(join(out, "results.json"), JSON.stringify({ meta, models, results }, null, 2));
      }
    }
  }

  const md = markdown(results, models, tasks, meta);
  writeFileSync(join(out, "results.md"), md);
  console.log(md);
  console.log(`Wrote ${join(out, "results.md")} and results.json`);

  if (opts.baseline) {
    const base = JSON.parse(readFileSync(opts.baseline, "utf8"));
    const passedBefore = new Set(base.results.filter((r) => r.pass).map((r) => `${r.task}|${r.model}`));
    const passedNow = new Set(results.filter((r) => r.pass).map((r) => `${r.task}|${r.model}`));
    const regressions = [...passedBefore].filter((k) => !passedNow.has(k) && results.some((r) => `${r.task}|${r.model}` === k));
    if (regressions.length) {
      console.log(`\nRegressions against ${opts.baseline}:`);
      for (const k of regressions) console.log(`  ${k.replace("|", " · ")}`);
      process.exit(3);
    }
    console.log(`\nNo regressions against ${opts.baseline}.`);
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
