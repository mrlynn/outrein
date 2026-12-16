# Everyday-task bench

A small benchmark of the jobs people actually hand the agent: fix a bug, add a feature, write tests, refactor, answer a question about a codebase, and file and data chores. Each task is a tiny project with a prompt and an automatic pass/fail check. It runs your local models through the app's own headless runner, so it exercises the same agent loop, tools, context window and history summaries as the app.

The point is to catch regressions like the 8k context window (PR #65) before they reach a chat: run it before and after a change to the agent loop and compare.

## Running it

You need Node 22 or later, Ollama running, and an OpenHarness binary.

```sh
# Build the binary once (a debug build is fine; the model is the slow part)
cargo build --manifest-path src-tauri/Cargo.toml

# Run every task against two models
OPENHARNESS_BIN=src-tauri/target/debug/openharness \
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
| `-m, --model KEY` | Model to run, repeatable. A bare Ollama name such as `qwen4:latest` means `ollama::qwen4:latest`; other backends take the full key from `openharness list models`. |
| `-t, --task ID` | Only these tasks, repeatable. A prefix such as `03` works. |
| `-r, --repeat N` | Runs per task and model. Local models vary run to run, so 3 gives a steadier picture. |
| `--bin PATH` | The binary. Defaults to `$OPENHARNESS_BIN`, then `openharness` on your PATH. |
| `--data-dir DIR` | App data folder. Defaults to a fresh temporary one, so every run sees default Settings and your own chats stay clean. Pass your real one to see the runs in the app's Runs view. |
| `--out DIR` | Where results go. Defaults to `bench/results/<date>-<time>/` (git-ignored). |
| `--baseline FILE` | An earlier `results.json`. Lists regressions and exits 3 when there are any. |
| `--keep` | Keep each run's workspace for a look afterwards. |
| `--self-test` | Each check must fail on the untouched fixture and pass on the reference solution. |

Each run gets a fresh copy of the task's fixture in a temporary folder and runs:

```
openharness --data-dir DIR --jsonl run -m MODEL -w WORKSPACE --ask allow \
  --memory off --skills off --subagents off --web-search off --image-gen off --no-mcp \
  --max-steps N --timeout SECS "PROMPT"
```

`--ask allow` because nobody is there to approve a shell command, and the extras are off so a run depends only on the model and the agent loop. Then the task's check looks at the workspace and the final answer.

## Output

`results.md` has a grid of tasks by model (result, time, model steps, prompt plus reply tokens), a row per run, and the check's output for each failure. `results.json` has the same rows for scripts and `--baseline`. `logs/` keeps every run's full JSONL event stream.

A failed run is labelled with why it ended:

| Label | Means |
| --- | --- |
| `fail` | The agent finished, but the check failed. |
| `step limit` | The turn used its tool steps (the task's `maxSteps`) without finishing. |
| `loop stop` | The loop guard stopped the turn: the same call with the same result four times. |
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

## Adding a task

Make a folder in `bench/tasks/` named `NN-short-name` with:

- `task.json`: `title`, `kind`, `prompt`, `maxSteps`, `timeoutSecs`.
- `fixture/`: the project the agent starts with.
- `check.mjs`: run as `node check.mjs WORKSPACE ANSWER_FILE`; exits 0 on a pass. `bench/lib/check.mjs` has helpers for running commands, hidden tests, and checking a file is unchanged. Keep hidden tests next to `check.mjs`, never in the fixture, so the agent can't see or edit them.
- A reference solution, for `--self-test`: a `solution/` folder copied over the fixture, a `solution.sh` run in the workspace, and/or `solution-answer.txt` used as the answer.

Run `npm run bench -- --self-test -t NN` before committing.

## Why not the Lab or probes

Probes score one model reply and never run tools, and the Lab compares settings on probes. These tasks need the whole loop: many tool steps, real files and commands, a growing history. The bench reuses the headless runner instead, so the runs are saved like any other and show up in Runs when you pass your own `--data-dir`.
