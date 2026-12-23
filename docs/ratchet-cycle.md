# Ratchet: cycles

A **cycle** takes one approved item from the [backlog](backlog.md), tries one small change for it, and measures the change with [fitness](fitness.md). The loop never applies anything. A change that measures better waits for you to apply it.

There are four lanes. **Tune** changes per-model settings, with no code and no build. **Fix** and **tool** change the app's own code: see [Code lanes](#code-lanes). **Bench** drafts new bench tasks from real failures for you to finish: see [Bench lane](#bench-lane). The code and bench lanes run when the project folder is a checkout of Outrein (a git repository with `src-tauri/Cargo.toml`) and a worker model is set; otherwise a run works the tune lane only.

The tune lane works in any project. It measures with the project's own `bench/` when there is one, and otherwise with the bench bundled with the app, so a project folder that isn't an Outrein checkout (or no folder at all) still runs. The bench needs Node.js.

## One cycle

1. **Pick.** The top approved item in a lane the run can work. Items that already have a change waiting for you are skipped. An item tried twice without a kept change (rejected or discarded) is parked with a note.
2. **Propose.** The worker model (the first model in the charter's budget, else the project's) gets the item, its evidence, the model's current settings and every earlier try. It answers with a hypothesis and 1 to 3 setting changes. The code checks them. If the model has no usable answer, after one repair turn, a rule for that kind of problem proposes instead. A change already tried for the item is never proposed again. When nothing new is left, the item is parked.
3. **Measure.** The same build of Outrein runs the bench twice: once with your current settings for the model, once with those plus the change. Tiers 1 and 2, plus tier 3 when `<data>/ratchet/held-out` (or `OUTREIN_BENCH_HELD_OUT`) has tasks. `--tier` lowers the cap. The settings reach the app under test through `OUTREIN_SETTINGS_OVERLAY`, a file only read for this. Nothing is saved to your settings.
4. **Decide.** The cycle is **kept** if fitness keeps it at the last tier: better beyond noise, nothing regressed, held-out no worse. Otherwise it is **rejected**, with the tier and reason.
5. **Review.** `outrein ratchet apply CYCLE` writes a kept change into your settings and marks the item done. `outrein ratchet discard CYCLE` turns it down. In the app, the same two choices are on the project page: **Apply** (or **Merge Branch** for a code change) and **Discard**.

## Code lanes

A fix or tool item needs a check command (a test that fails now and should pass) before it can be approved. Its cycle goes like this:

1. **Goal.** A [Goal](goal.md) runs in its own worktree on a branch `outrein/ratchet-…` cut from `main` (or the checkout's `HEAD` when there is no `main`). Its objective names the item, its evidence and the charter's mission; its finish line is the item's check. It gets 12 turns and 60 minutes, plans first, and never asks you anything. Its chat is titled "Ratchet: …" in the project.
2. **Guard.** While the Goal runs, `write_file` and `search_replace` refuse any path on the protected list: the always-off-limits list (bench, charter, ratchet and fitness code, rules, hooks, folders, `.github`) plus the charter's own off-limits paths. The trace shows "Protected path · blocked".
3. **Diff check.** If the Goal didn't pass, changed nothing, or its branch touches a protected path anyway (for example through `run_shell`), the cycle is rejected before anything is built.
4. **Build.** Both sides are built with the `ratchet` cargo profile (release without LTO, incremental) into one shared target folder, `CARGO_TARGET_DIR` or `<data>/ratchet/target`, so the second build reuses most of the first. The baseline for a commit is built once in a throwaway worktree and kept in `<data>/ratchet/builds/base-<sha>`. The candidate's binary is deleted after measuring. Builds don't need npm: a placeholder `dist/index.html` is written when there is none, since the headless runner never shows the web UI. A build that fails or takes over an hour fails the cycle, with the log next to the binary.
5. **Measure.** Fitness runs both binaries with your current settings for the model on both sides, so only the code differs.
6. **Review.** `outrein ratchet apply CYCLE` merges the branch into your checkout, which must be on the branch the change started from. `outrein ratchet discard CYCLE` removes the branch and worktree.

Branches of rejected, failed, stopped and discarded code cycles are kept for 7 days so you can look at them, then removed at the start of the next run. Kept changes stay until you decide.

## Bench lane

The bench is how the loop is judged, so the loop never changes it. A bench item instead gets a **draft**: the worker model is asked for a task (title, kind, prompt, the fixture it needs, how the check should decide), with one repair turn, and a plain draft from the item itself when the model's answer can't be used. The draft is written to `<data>/ratchet/bench-drafts/<cycle>/` as `task.json` and a `README.md` that says what is left to build. It waits for review like a kept change, with nothing measured. **Mark as Added** (headless `apply`) records that you finished it and copied it into `bench/tasks`; **Discard** deletes the draft. Collecting ideas adds a bench item next to the fix item for every stuck or failed goal.

## Nights

Turn on **Run on its nights** on the Runs card (or `outrein ratchet nightly PROJECT on`). The app then starts a run by itself:

- On the charter's nights, from Sleep's scheduled time when Sleep is scheduled (02:00 when it isn't), up to three hours late if the Mac was busy or asleep, once a night.
- After Sleep, on a night both are scheduled: it waits for Sleep's night to start and end first. Sleep never starts while a run is going, and a run never starts while Sleep is.
- Only after 15 minutes without you using the app, and plugged in when the charter says so.
- For the charter's hours a night, up to 50 cycles.
- If you start chatting while it runs, it stops after the current step so the model is yours again. The cycle is recorded as stopped and its branch kept.

When a night run ends, the app sends a notification (if notifications are on) with how many cycles ran and how many wait for review, and Home shows the same.

## Weekly digest

The Runs card shows **This week**: cycles, applied, waiting, not kept, what it is stuck on (items tried twice without a kept change), and the bench baseline at the start and end of the week. After a night run, when the last digest is six days old or more, the app writes it to the project wiki as `pages/ratchet/week-YYYY-MM-DD.md`. `outrein ratchet digest PROJECT [--days N]` prints it as JSON.

## What the tune lane may change

Per model, stored as `<name>.<model key>`:

| Setting | Values |
| --- | --- |
| `tool_mode` | auto, native, prompt |
| `temperature` | 0 to 1.5 |
| `top_p` | 0.05 to 1 |
| `top_k` | 1 to 200 |
| `num_ctx` | 2,048 to 131,072 |
| `num_predict` | 256 to 32,768 |
| `think` | on, off |
| `model_note` | up to 800 characters, added to the agent's system prompt for that model only |

`model_note` is new in this update. You can also set it by hand, for example `model_note.ollama::qwen3.5:9b`.

The step limit isn't on the list, because the bench sets its own for each task, so a change to it couldn't be measured. Anything else, such as permissions, hooks or folders, is refused when the overlay is read and again when a change is applied.

## In the app

- **Project page.** Under the charter, the **Runs** card starts a run (1, 3, 5 or 10 cycles), shows what it is trying now with a **Stop** button, shows its [log](#the-log) as it happens, says why a run paused, and lists kept changes under **Waiting for you** with their bench numbers, what changed and the verdict. The backlog stays below it.
- **Logbook.** The Dream Journal gets a **Ratchet** tab once any cycle has run: what is running now and on which project, with its live log, then every cycle from every project, kept or not, grouped by day, with the numbers first. ⌘K "Ratchet Logbook" opens it. When the project has a wiki, the app also rewrites `pages/ratchet/log.md` after every cycle.
- **Home.** A line under the Dream Journal teaser: what is running, or how many cycles ran in the last day and how many changes wait for review. It opens the project with changes waiting.
- **Menu bar.** A Ratchet section while a run goes or changes wait: "Trying in Outrein: …" with **Stop Ratchet**, and one row per project with changes to review. ⌘K "Stop Ratchet" does the same while a run goes.

A run started in the app runs in the app's process and ends if you quit it. A run from a terminal shows in the app too, since both use the same lock and database.

## The log

Every cycle writes down what it does as it does it. While a run goes, the Runs card shows the part it is in, the step it is on and for how long, and how many of the bench tasks are done, above a list of every step so far. The list follows the newest line unless you scroll up. **Show Log** on a finished cycle, on the Runs card or in the logbook, opens the same list.

- **Tune:** asking the model for a change, what it proposed, then every bench task for both sides, with how each went, and the verdict per tier.
- **Fix and tool:** the Goal's setup, turns, tool calls and checks, both builds, then the bench.
- **Your own project:** the Goal, then each of the charter's commands on `main` and on the change.

Held-out tasks appear as `held-out-01` and so on, without how they went, so the log can't teach the tasks to anyone.

The log is `<data>/ratchet/logs/<cycle>.jsonl`, one JSON object per line, on this Mac only. A run in a terminal writes it too, so the app shows that run live. Logs are removed 30 days after their last line. Cycles from before logs were kept have none.

## When a run stops

- It has run `--cycles` cycles (default 3), or used up its hours (`--hours`, default the charter's hours per night).
- The number of kept changes waiting for you reaches the charter's review cap (default 5).
- The last 5 measured changes were all rejected.
- There's nothing approved left to try in the lanes the run can work.
- `outrein ratchet stop` was run. It writes `<data>/ratchet/STOP`, and the running Goal turn, build or bench is stopped within a second or two. The cycle is recorded as stopped. A new run clears the file.

Only one run can go at a time, across all projects. While one goes, the Runs card of every other project says which project it is on and links to it. A lock file in `<data>/ratchet/` enforces it, and the lock goes away when the process ends. If a run dies, its unfinished cycle is marked stopped at the next run.

## Where it lives

Cycles are kept in the `ratchet_cycles` table (migration v37). Fitness runs that used a settings overlay are marked in `fitness_runs.settings`, so the backlog only reads plain baseline runs. The code is in `src-tauri/src/ratchet.rs`, which the always-off-limits rule covers.

## Headless

```sh
outrein ratchet run "My Project"                       # up to 3 cycles, k=3, tier 3 if held-out tasks exist
outrein ratchet run "My Project" --cycles 1 --repeat 2 --bench ~/code/outrein
outrein ratchet status "My Project"                    # running, waiting for review, recent cycles
outrein ratchet log "My Project" [--cycle CYCLE_ID]    # the latest cycle's log, step by step
outrein ratchet apply CYCLE_ID
outrein ratchet discard CYCLE_ID
outrein ratchet stop
```

A cycle is slow. A code cycle adds a Goal and two builds on top of measuring. With one model, tier 2 at k=3 is 120 agent runs, half of them for the baseline. Cached baseline runs are reused while your settings, the build and the model don't change.
