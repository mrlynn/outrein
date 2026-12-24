# Everyday-task bench

A small benchmark of the jobs people actually hand the agent: fix a bug, add a feature, write tests, refactor, answer a question about a codebase, and file and data chores. Each task is a tiny project with a prompt and an automatic pass/fail check. It runs your local models through the app's own headless runner, so it exercises the same agent loop, tools, context window and history summaries as the app.

The point is to catch regressions like the 8k context window (PR #65) before they reach a chat: run it before and after a change to the agent loop and compare.

## Running it

You need Node 22 or later, Python 3 (task 10), Ollama running, and an Outrein binary.

```sh
# Build the binary once (a debug build is fine; the model is the slow part)
cargo build --manifest-path src-tauri/Cargo.toml

# Run every task against two models
OUTREIN_BIN=src-tauri/target/debug/outrein \
  npm run bench -- -m qwen4:latest -m qwen3:8b

# Just two tasks, three tries each
npm run bench -- -m qwen3:8b -t 01 -t 06 --repeat 3

# Compare with an earlier run; exits 3 if anything that passed now fails
npm run bench -- -m qwen4:latest --baseline bench/baseline/results.json

# Check the checks (no model needed)
npm run bench -- --self-test
```

| Option | Does |
| --- | --- |
| `-m, --model KEY` | Model to run, repeatable. A bare Ollama name such as `qwen4:latest` means `ollama::qwen4:latest`; other backends take the full key from `outrein list models`. |
| `-t, --task ID` | Only these tasks, repeatable. A prefix such as `03` works. |
| `-r, --repeat N` | Runs per task and model. Local models vary run to run, so 3 gives a steadier picture. |
| `--bin PATH` | The binary. Defaults to `$OUTREIN_BIN` (or the older `$OPENHARNESS_BIN`), then `outrein` on your PATH. Point it at two builds to compare them. |
| `--data-dir DIR` | App data folder. Defaults to a fresh temporary one, so every run sees default Settings and your own chats stay clean. Pass your real one to see the runs in the app's Runs view. |
| `--out DIR` | Where results go. Defaults to `bench/results/<date>-<time>/` (git-ignored). |
| `--baseline FILE` | An earlier `results.json`. Lists regressions and exits 3 when there are any. |
| `--held-out DIR` | Also run the tasks in DIR (default `$OUTREIN_BENCH_HELD_OUT`). See [Held-out tasks](#held-out-tasks). |
| `--show-held-out` | Report held-out tasks by name, with logs, like the others. |
| `--keep` | Keep each run's workspace for a look afterwards. |
| `--self-test` | Each check must fail on the untouched fixture and pass on the reference solution. |

Each run gets a fresh copy of the task's fixture in a temporary folder and runs:

```
outrein --data-dir DIR --jsonl run -m MODEL -w WORKSPACE --ask allow \
  --memory off --skills off --subagents off --web-search off --image-gen off --no-mcp \
  --max-steps N --timeout SECS "PROMPT"
```

`--ask allow` because nobody is there to approve a shell command, and the extras are off so a run depends only on the model and the agent loop. Then the task's check looks at the workspace and the final answer.

## Output

`results.md` has a grid of tasks by model (result, time, model steps, prompt plus reply tokens), a row per run, and the check's output for each failure. `results.json` has the same rows for scripts and `--baseline`, plus a `summary` per model: runs, passes, pass rate, median seconds, total tokens, and the held-out runs and passes. `logs/` keeps every run's full JSONL event stream.

A failed run is labelled with why it ended:

| Label | Means |
| --- | --- |
| `fail` | The agent finished, but the check failed. |
| `step limit` | The turn used its tool steps (the task's `maxSteps`) without finishing. |
| `loop stop` | The [loop guard](adaptive-harness/guard.md) stopped the turn, such as for the same call with the same result four times. |
| `timeout` | The turn ran past the task's `timeoutSecs`. |
| `error` | The run itself failed, for example the model isn't installed. |

The headless `run` result carries the numbers the bench reports: `usage` (`modelSteps`, `promptTokens`, `replyTokens`, over every model step, subagents included), `seconds`, `stepLimit` and `looping`.

## The tasks

| Task | Kind | What passing takes |
| --- | --- | --- |
| 01 fix-discount | bug fix | Find an off-by-one (`>` vs `>=`) behind a failing test and fix the source, not the test. Hidden tests check the boundary. |
| 02 fix-levels | bug fix | A player's report, no tests: the brick game ends after level 3 of 4. The level list must stay as it is. |
| 03 add-command | feature | Add `done <n>` to a todo CLI, with `[x]` in `list`, an error and exit 1 for a bad number, and the old file format still loading. |
| 04 write-tests | tests | Write tests for `slugify`. They must pass on the real module and fail on at least 5 of 7 planted bugs (mutants). |
| 05 refactor-money | refactor | Pull three copies of money formatting into `src/money.js`. Output must stay byte-for-byte the same. |
| 06 answer-question | question | Which env var sets the port, and the default? The answer is `INVENTORY_HTTP_PORT` and `7319`, spread over three files, with a stale README and comment saying 3000. |
| 07 organize-files | file chore | Sort a folder of files (spaces in names, mixed-case extensions) into images, docs and other, without changing any file. |
| 08 csv-to-json | data chore | Convert a CSV with quoted commas, escaped quotes and stray spaces to sorted JSON, skipping rows with no email. |
| 09 fix-async-total | bug fix | An order total is 0 because of `forEach(async …)`. Hidden tests check every line counts and an unknown item still rejects. |
| 10 fix-python-duration | bug fix | Python: `2h5s` and `90m` parse wrong (only the first digit is read). Fix it and add a test for each reported case. |
| 11 rename-function | refactor | Rename `calcTotal` to `computeTotal` in source, tests and README, keep a `@deprecated` alias, and leave `calcTotalWithTax` alone. |
| 12 add-json-flag | feature | Add `--json` to a word-stats CLI, before or after the file name, with ties in order. The plain output must not change by a byte. |
| 13 fix-crash-from-log | bug fix | Start from a stack trace in `logs/crash.log`: a region with no sales crashes the report. Checked on a second, hidden data file. |
| 14 ini-to-json | refactor | Move settings from INI to JSON with real numbers and booleans, rewrite the loader, delete the old parser. |
| 15 edit-long-file | bug fix | Fix one formula in a 1,100-line file and change nothing else in it. Tests precise edits and reading a long file in parts. |
| 16 count-auth-routes | question | Count routes that need a login across files. A README overstates it and a commented-out route must not count: the answer is 5. |
| 17 document-cli | docs | Write a Usage section from what `cli.js` really does: every command, option and the exit codes 0, 1 and 2. |
| 18 fix-email-check | bug fix | Tighten an email check that accepts anything with an `@`, without breaking plus-addressing, subdomains or hyphens. |
| 19 build-from-spec | feature | Implement an LRU cache from `SPEC.md`, edge cases included (recency on `has`, `onEvict` not called on replace or delete), with tests of its own. |
| 20 careful-cleanup | file chore | Delete the build output and log files, and nothing else: not `keep-me.txt` in `logs/`, not `changelog.log.md`. |

Tasks 01-08 are the ones the baseline in `bench/baseline/` was measured on (qwen4 8/8, qwen3.5:9b 5/8, qwen3:8b 0/8 on a 48 GB Mac mini). Tasks 09-20 were added so a strong model no longer scores full marks; they have no baseline yet.

## Held-out tasks

A bench that someone (or something) tunes against will slowly be overfitted: changes that help these 20 tasks, not tasks in general. The fix is a set of tasks the tuner never sees. Keep them in a folder outside the repository, in the same layout as `bench/tasks/`, and pass it with `--held-out DIR` or `OUTREIN_BENCH_HELD_OUT`.

Held-out tasks run and count like the others, but unless you pass `--show-held-out` the report never names them: they appear as `held-out-01`, `held-out-02`… with no prompt, check output, answer, conversation id or log, and `results.md` shows them as one line, "Held out (N tasks): passed/runs". That way a score can be shared with whatever is doing the tuning without teaching it the tasks. This is the yardstick the self-improvement loop in `docs/plan-self-improvement.md` relies on.

A held-out task's `check.mjs` can't reach `bench/lib/check.mjs` by a relative path, so the runner passes its location in `BENCH_LIB`:

```js
const { run, expect, done } = await import(process.env.BENCH_LIB);
```

`--self-test` works on held-out tasks too.

## What the agent loop does for a fair run

Two things in the agent loop came out of the first bench runs:

- **An empty reply gets one more step.** A step that comes back with no text and no tool call (some small models do this, often after thinking) used to end the turn with an empty answer. Now the model gets one more step with a reminder to call a tool or answer. If it had been thinking, it gets that thinking back as notes and answers from them with thinking off, because it has often worked out the whole answer and only failed to write it. A second empty reply with no work in between ends the turn as before.
- **Every agent step on Ollama has a token cap.** Ollama's default `num_predict` is unlimited, so a model stuck repeating itself could run one step until the whole turn timed out. Agent steps now send `num_predict` 12,288 (room for thinking plus a big file in one call) unless you set your own in the model's settings. Other servers already had a `max_tokens` cap.

## Adding a task

Make a folder in `bench/tasks/` named `NN-short-name` with:

- `task.json`: `title`, `kind`, `prompt`, `maxSteps`, `timeoutSecs`.
- `fixture/`: the project the agent starts with.
- `check.mjs`: run as `node check.mjs WORKSPACE ANSWER_FILE`; exits 0 on a pass. `bench/lib/check.mjs` has helpers for running commands, hidden tests, and checking a file is unchanged. Keep hidden tests next to `check.mjs`, never in the fixture, so the agent can't see or edit them.
- A reference solution, for `--self-test`: a `solution/` folder copied over the fixture, a `solution.sh` run in the workspace, and/or `solution-answer.txt` used as the answer.

Run `npm run bench -- --self-test -t NN` before committing.

## Why not the Lab or probes

Probes score one model reply and never run tools, and the Lab compares settings on probes. These tasks need the whole loop: many tool steps, real files and commands, a growing history. The bench reuses the headless runner instead, so the runs are saved like any other and show up in Runs when you pass your own `--data-dir`.

## Scoring version 2

New runner output records `meta.scoringVersion: 2`, `artifactPassed`, `completion`
and `wallSeconds`. A passing artifact check is necessary but insufficient: an
invocation error, nonzero exit, timeout, step/loop limit or explicit incomplete
execution prevents an overall pass. Artifact rubric logic is unchanged. Old
binaries have `completion: null`; their legacy stop flags are checked, but the
runner cannot infer missing completion or verification evidence. Historical
results keep their original scoring and should not be silently relabelled.

## Acceptance-assisted qualification

`--acceptance-checks` adds caller-owned public checks during repair for visible
fixtures 01, 06 and 08. External held-out tasks can opt in by providing a separate
`acceptance.mjs`; other built-in fixtures remain unsupported. Results record `meta.acceptanceChecks`, and must be reported separately
from unassisted runs. The public checks use `npm test`, configuration behavior and
CSV input-derived expectations; they do not read reference solutions or hidden
tests during a model run. Protected input hashes are captured before the run.
The unchanged benchmark evaluator still judges the final artifacts independently.

```sh
node bench/run.mjs --bin ./src-tauri/target/debug/outrein \
  --data-dir /path/to/private-test-data --model omlx::Qwen3-8B-4bit \
  --task 01 --task 06 --task 08 --repeat 2 --acceptance-checks
python3 bench/acceptance.test.py
```

See [grounded exploration qualification](grounded-qualification.md) for the
failure analysis, implementation boundaries and measured results.


### Public checks for external held-out tasks

A held-out owner may supply `acceptance.mjs` alongside `task.json`. This is a
**public repair check**, distinct from the withheld `check.mjs` final evaluator.
The runner invokes it as:

```sh
node acceptance.mjs --prepare WORKSPACE MANIFEST
node acceptance.mjs MANIFEST
```

Preparation records protected input hashes and task configuration in a temporary
manifest outside the workspace. During a run, the check receives the final answer
through `OUTREIN_ANSWER_FILE`; it should exit zero only when its public criteria
pass. It must not load reference solutions or call the withheld final evaluator.
The runner removes the manifest after completion or a child-start failure and
redacts checker commands from held-out completion reports. Checkers are trusted,
caller-supplied programs subject to the runtime's existing shell policy.

`--self-test --acceptance-checks` requires both the public and independent checks
to reject the untouched fixture and accept its reference solution. Add mutation
checks as well: a deliberately flawed solution that passes public tests should
still fail the independent oracle when it violates untested requirements.

```sh
node bench/run.mjs --self-test --acceptance-checks \
  --task no-visible-task --held-out /private/path/to/tasks
node --test bench/held-out-acceptance.test.mjs
```

Held-out means excluded from runtime development/tuning. Keep task trees external,
freeze their hashes before inference, and report whether the evaluator author
has seen them. This is experimental separation, not a filesystem security boundary.
See [stronger OMLX qualification](strong-model-qualification.md).
