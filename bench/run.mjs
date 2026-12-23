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
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const HERE = import.meta.dirname;
const TASKS = join(HERE, "tasks");

const HELP = `Usage: node bench/run.mjs [options]

  -m, --model KEY     Model to run (repeatable). "qwen4:latest" means ollama::qwen4:latest.
  -t, --task ID       Only these tasks (repeatable; a prefix such as 03 works).
  -r, --repeat N      Runs per task and model (default 1).
      --bin PATH      The Outrein binary (default $OUTREIN_BIN, then "outrein").
      --data-dir DIR  App data folder for the runs (default: a fresh one per invocation,
                      so Settings are the defaults and your chats stay clean).
      --out DIR       Where to write results.json and results.md
                      (default bench/results/<date>-<time>).
      --baseline FILE A results.json from an earlier run. Tasks that passed there and
                      fail now are listed as regressions, and the exit code is 3.
      --held-out DIR  Also run the tasks in DIR (default $OUTREIN_BENCH_HELD_OUT). They
                      count in the totals, but the report names none of them and
                      keeps no logs, answers or check output for them, so whatever
                      reads the report (a person tuning, or an improvement loop)
                      can't learn the tasks. Keep DIR outside the repository.
      --show-held-out Report held-out tasks like any other (for whoever owns them).
      --acceptance-checks  Run public checks during repair (01/06/08, or an external
                      held-out task's acceptance.mjs; never its final check.mjs).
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
    bin: { type: "string", default: process.env.OUTREIN_BIN || process.env.OPENHARNESS_BIN || "outrein" },
    "held-out": { type: "string", default: process.env.OUTREIN_BENCH_HELD_OUT },
    "show-held-out": { type: "boolean", default: false },
    "data-dir": { type: "string" },
    out: { type: "string" },
    baseline: { type: "string" },
    keep: { type: "boolean", default: false },
    "acceptance-checks": { type: "boolean", default: false },
    "self-test": { type: "boolean", default: false },
    help: { type: "boolean", short: "h", default: false },
  },
});

if (opts.help) {
  console.log(HELP);
  process.exit(0);
}

function tasksIn(root, heldOut) {
  return readdirSync(root)
    .filter((id) => existsSync(join(root, id, "task.json")))
    .sort()
    // -t picks visible tasks only; held-out tasks always run, since their
    // names aren't meant to be known.
    .filter((id) => heldOut || opts.task.length === 0 || opts.task.some((t) => id === t || id.startsWith(t)))
    .map((id) => ({ id, dir: join(root, id), heldOut, ...JSON.parse(readFileSync(join(root, id, "task.json"), "utf8")) }));
}

function loadTasks() {
  const tasks = tasksIn(TASKS, false);
  const dir = opts["held-out"];
  if (dir) {
    if (!existsSync(dir)) {
      console.error(`held-out folder not found: ${dir}`);
      process.exit(2);
    }
    const held = tasksIn(resolve(dir), true);
    // Held-out tasks get neutral names unless their owner asks to see them.
    held.forEach((t, i) => {
      t.realId = t.id;
      if (!opts["show-held-out"]) {
        t.id = `held-out-${String(i + 1).padStart(2, "0")}`;
        t.title = "(held out)";
      }
    });
    tasks.push(...held);
  }
  return tasks;
}

/** True when a task's details stay out of the report. */
function hidden(task) {
  return task.heldOut && !opts["show-held-out"];
}

function freshWorkspace(task) {
  const ws = realpathSync(mkdtempSync(join(tmpdir(), `outrein-bench-${hidden(task) ? "h" : task.id}-`)));
  cpSync(join(task.dir, "fixture"), ws, { recursive: true });
  return ws;
}

function check(task, workspace, answer) {
  const answerFile = join(workspace, "..", `${workspace.split("/").pop()}.answer.txt`);
  writeFileSync(answerFile, answer ?? "");
  const out = spawnSync("node", [join(task.dir, "check.mjs"), workspace, answerFile], {
    encoding: "utf8",
    timeout: 300_000,
    // Held-out tasks live outside the repository, so they find the check
    // helpers through this instead of a relative import.
    env: { ...process.env, BENCH_LIB: pathToFileURL(join(HERE, "lib", "check.mjs")).href },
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

// The public checker and withheld final oracle are deliberately distinct files.
function prepareAcceptance(task, workspace) {
  const manifest = `${workspace}.acceptance.json`;
  const executable = task.heldOut ? process.execPath : "python3";
  const checker = task.heldOut ? join(task.dir, "acceptance.mjs") : join(HERE, "acceptance.py");
  const prefix = task.heldOut ? [] : [task.id.slice(0, 2)];
  const prepared = spawnSync(executable, [checker, "--prepare", ...prefix, workspace, manifest], { encoding: "utf8", timeout: 30_000 });
  if (prepared.status !== 0) {
    rmSync(manifest, { force: true });
    throw new Error(hidden(task) ? "Held-out public acceptance setup failed." : `Acceptance setup failed: ${prepared.stderr || prepared.stdout}`);
  }
  const quote = (value) => "'" + value.replaceAll("'", "'\"'\"'") + "'";
  const args = [checker, manifest];
  return { manifest, executable, args, command: [executable, ...args].map(quote).join(" ") };
}

function checkAcceptance(task, workspace, answer) {
  const prepared = prepareAcceptance(task, workspace);
  const answerFile = `${workspace}.acceptance-answer.txt`;
  try {
    writeFileSync(answerFile, answer ?? "");
    const result = spawnSync(prepared.executable, prepared.args, {
      encoding: "utf8", timeout: 30_000,
      env: { ...process.env, OUTREIN_ANSWER_FILE: answerFile },
    });
    return result.status === 0;
  } finally {
    rmSync(answerFile, { force: true });
    rmSync(prepared.manifest, { force: true });
  }
}

function selfTest(tasks) {
  let ok = true;
  for (const task of tasks) {
    const bare = freshWorkspace(task);
    const before = check(task, bare, "");
    const solved = freshWorkspace(task);
    const answer = applySolution(task, solved);
    const after = check(task, solved, answer);
    const acceptanceGood = !opts["acceptance-checks"] || (!checkAcceptance(task, bare, "") && checkAcceptance(task, solved, answer));
    const good = !before.pass && after.pass && acceptanceGood;
    ok &&= good;
    console.log(`${good ? "ok  " : "BAD "} ${task.id}  fixture ${before.pass ? "passes (should fail)" : "fails"}, solution ${after.pass ? "passes" : "fails (should pass)"}`);
    if (!after.pass) console.log(after.output.replace(/^/gm, "      "));
    if (!acceptanceGood) console.log("      public acceptance self-test failed");
    rmSync(bare, { recursive: true, force: true });
    rmSync(solved, { recursive: true, force: true });
  }
  process.exit(ok ? 0 : 1);
}

function modelKey(name) {
  return name.includes("::") ? name : `ollama::${name}`;
}

/** Runs one task through `outrein run` and resolves with its result line. */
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
  let acceptanceFile;
  if (opts["acceptance-checks"]) {
    const prepared = prepareAcceptance(task, workspace);
    acceptanceFile = prepared.manifest;
    args.splice(args.length - 1, 0, "--check", prepared.command, "--check-retries", "2");
  }
  return new Promise((done) => {
    const started = Date.now();
    const child = spawn(opts.bin, args, { stdio: ["ignore", "pipe", "pipe"] });
    const log = logFile ? createWriteStream(logFile) : { write() {}, end() {} };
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
      if (acceptanceFile) rmSync(acceptanceFile, { force: true });
      done({ exitCode: null, wallSeconds: 0, result: { ok: false, error: `could not start ${opts.bin}: ${err.message}` } });
    });
    child.on("close", (code) => {
      clearTimeout(killer);
      if (pending.includes('"type":"result"')) last = pending;
      log.end();
      if (acceptanceFile) rmSync(acceptanceFile, { force: true });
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

/** Per model: runs, passes and costs, overall and for the held-out tasks. */
function summarize(results, models) {
  const summary = {};
  for (const m of models) {
    const runs = results.filter((r) => r.model === m);
    const passed = runs.filter((r) => r.pass).length;
    const held = runs.filter((r) => r.heldOut);
    const sorted = runs.map((r) => r.seconds ?? 0).sort((a, b) => a - b);
    summary[m] = {
      runs: runs.length,
      passed,
      passRate: runs.length ? passed / runs.length : 0,
      medianSeconds: sorted.length ? sorted[Math.floor(sorted.length / 2)] : 0,
      tokens: runs.reduce((s, r) => s + (r.promptTokens ?? 0) + (r.replyTokens ?? 0), 0),
      heldOut: held.length ? { runs: held.length, passed: held.filter((r) => r.pass).length } : undefined,
    };
  }
  return summary;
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
  for (const task of tasks.filter((t) => !hidden(t))) {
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
  if (tasks.some(hidden)) {
    const held = models.map((m) => {
      const runs = results.filter((r) => r.model === m && r.heldOut);
      return `${runs.filter((r) => r.pass).length}/${runs.length}`;
    });
    lines.push(`| Held out (${tasks.filter(hidden).length} tasks) | ${held.join(" | ")} |`);
  }
  lines.push(`| **Total** | ${totals.join(" | ")} |`, "");
  lines.push("Each cell: result · time · model steps · prompt + reply tokens.", "");
  lines.push("## Runs", "");
  lines.push("| Task | Model | Result | Time | Steps | Tool calls (failed) | Prompt tok | Reply tok | Tok/s |");
  lines.push("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
  for (const r of results.filter((r) => !r.hidden)) {
    lines.push(
      `| ${r.task} | ${r.model} | ${outcome(r)} | ${fmtSeconds(r.seconds)} | ${r.modelSteps} | ${r.toolCalls} (${r.failedToolCalls}) | ${fmtTokens(r.promptTokens)} | ${fmtTokens(r.replyTokens)} | ${r.tokensPerSecond?.toFixed(1) ?? "–"} |`,
    );
  }
  const failures = results.filter((r) => !r.pass && !r.hidden);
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
  if (opts["acceptance-checks"] && tasks.some((task) => task.heldOut
    ? !existsSync(join(task.dir, "acceptance.mjs"))
    : !["01", "06", "08"].includes(task.id.slice(0, 2)))) {
    throw new Error("Acceptance feedback requires visible 01/06/08 or a held-out public acceptance.mjs (separate from check.mjs).");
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
  const dataDir = opts["data-dir"] ? resolve(opts["data-dir"]) : mkdtempSync(join(tmpdir(), "outrein-bench-data-"));
  const commit = spawnSync("git", ["rev-parse", "--short", "HEAD"], { cwd: HERE, encoding: "utf8" }).stdout?.trim();
  const host = spawnSync("hostname", [], { encoding: "utf8" }).stdout?.trim() || "unknown host";
  const meta = { scoringVersion: 2, acceptanceChecks: opts["acceptance-checks"], date: new Date().toISOString(), host, bin: opts.bin, commit, dataDir };

  const results = [];
  const total = tasks.length * models.length * repeat;
  let n = 0;
  for (const model of models) {
    for (const task of tasks) {
      for (let i = 0; i < repeat; i++) {
        n += 1;
        process.stderr.write(`[${n}/${total}] ${task.id} · ${model} … `);
        const workspace = freshWorkspace(task);
        const logFile = hidden(task) ? null : join(out, "logs", `${task.id}--${model.replace(/[^\w.-]+/g, "_")}--${i + 1}.jsonl`);
        const run = await runAgent(task, model, workspace, dataDir, logFile);
        const res = run.result.result ?? {};
        const calls = res.toolCalls ?? [];
        const verdict = run.result.ok ? check(task, workspace, res.answer) : { pass: false, output: "" };
        const secret = hidden(task);
        const row = {
          task: task.id,
          kind: secret ? undefined : task.kind,
          heldOut: task.heldOut || undefined,
          hidden: secret || undefined,
          model,
          attempt: i + 1,
          pass: verdict.pass && run.result.ok && run.exitCode === 0 && !res.timedOut && !res.stepLimit && !res.looping && (res.completion ? res.completion.execution === "finished" : true),
          artifactPassed: verdict.pass,
          completion: secret && res.completion
            ? { ...res.completion, reason: res.completion.reason ? "(held out)" : null,
              verification: { ...res.completion.verification, command: res.completion.verification?.command ? "(held out)" : null } }
            : res.completion ?? null,
          wallSeconds: run.wallSeconds,
          check: secret ? undefined : verdict.output,
          error: !run.result.ok ? (secret ? "(held out)" : run.result.error)
            : run.result.gate?.passed === false ? (secret ? "(held out)" : run.result.gate.reason) : undefined,
          gate: secret ? undefined : run.result.gate ?? null,
          exitCode: run.exitCode,
          seconds: res.seconds ?? run.wallSeconds,
          modelSteps: res.usage?.modelSteps ?? 0,
          promptTokens: res.usage?.promptTokens ?? 0,
          replyTokens: res.usage?.replyTokens ?? 0,
          toolCalls: calls.length,
          failedToolCalls: calls.filter((c) => !c.ok).length,
          stepLimit: res.stepLimit ?? null,
          looping: res.looping ?? false,
          handoffOffered: res.handoffOffered ?? Boolean(res.handoff),
          timedOut: res.timedOut ?? false,
          tokensPerSecond: res.tokensPerSecond ?? null,
          conversationId: secret ? undefined : res.conversationId,
          answer: secret ? undefined : (res.answer ?? "").slice(0, 2000),
          workspace: opts.keep ? workspace : undefined,
        };
        results.push(row);
        if (!opts.keep) rmSync(workspace, { recursive: true, force: true });
        process.stderr.write(`${outcome(row)} in ${fmtSeconds(row.seconds)}, ${row.modelSteps} steps\n`);
        writeFileSync(join(out, "results.json"), JSON.stringify({ meta, models, summary: summarize(results, models), results }, null, 2));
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
