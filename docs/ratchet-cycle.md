# Self-improvement (Ratchet): cycles and the tune lane

A **cycle** takes one approved item from the [backlog](backlog.md), tries one small change for it, and measures the change with [fitness](fitness.md). The loop never applies anything. A change that measures better waits for you to apply it.

This first version runs the **tune** lane only: changes to per-model settings, with no code and no build. Fix and tool items wait for the code lanes, which come next.

## One cycle

1. **Pick.** The top approved item in the tune lane. Items that already have a change waiting for you are skipped. An item tried twice without a kept change (rejected or discarded) is parked with a note.
2. **Propose.** The worker model (the first model in the charter's budget, else the project's) gets the item, its evidence, the model's current settings and every earlier try. It answers with a hypothesis and 1 to 3 setting changes. The code checks them. If the model has no usable answer, after one repair turn, a rule for that kind of problem proposes instead. A change already tried for the item is never proposed again. When nothing new is left, the item is parked.
3. **Measure.** The same build of Outrein runs the bench twice: once with your current settings for the model, once with those plus the change. Tiers 1 and 2, plus tier 3 when `<data>/ratchet/held-out` (or `OUTREIN_BENCH_HELD_OUT`) has tasks. `--tier` lowers the cap. The settings reach the app under test through `OUTREIN_SETTINGS_OVERLAY`, a file only read for this. Nothing is saved to your settings.
4. **Decide.** The cycle is **kept** if fitness keeps it at the last tier: better beyond noise, nothing regressed, held-out no worse. Otherwise it is **rejected**, with the tier and reason.
5. **Review.** `outrein ratchet apply CYCLE` writes a kept change into your settings and marks the item done. `outrein ratchet discard CYCLE` turns it down. The Ratchet page in the app comes in a later update.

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

## When a run stops

- It has run `--cycles` cycles (default 3), or used up its hours (`--hours`, default the charter's hours per night).
- The number of kept changes waiting for you reaches the charter's review cap (default 5).
- The last 5 measured changes were all rejected.
- There's nothing approved in the tune lane left to try.
- `outrein ratchet stop` was run. It writes `<data>/ratchet/STOP`, and the running bench is killed within a second. The cycle is recorded as stopped. A new run clears the file.

Only one run can go at a time. A lock file in `<data>/ratchet/` enforces it, and the lock goes away when the process ends. If a run dies, its unfinished cycle is marked stopped at the next run.

## Where it lives

Cycles are kept in the `ratchet_cycles` table (migration v37). Fitness runs that used a settings overlay are marked in `fitness_runs.settings`, so the backlog only reads plain baseline runs. The code is in `src-tauri/src/ratchet.rs`, which the always-off-limits rule covers.

## Headless

```sh
outrein ratchet run "My Project"                       # up to 3 cycles, k=3, tier 3 if held-out tasks exist
outrein ratchet run "My Project" --cycles 1 --repeat 2 --bench ~/code/outrein
outrein ratchet status "My Project"                    # running, waiting for review, recent cycles
outrein ratchet apply CYCLE_ID
outrein ratchet discard CYCLE_ID
outrein ratchet stop
```

A cycle is slow. With one model, tier 2 at k=3 is 120 agent runs, half of them for the baseline. Cached baseline runs are reused while your settings, the build and the model don't change.
