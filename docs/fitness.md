# Self-improvement (Ratchet): fitness

Fitness answers one question: is a new build of Outrein better than the one it would replace? It runs the [bench](bench.md) with both builds on the same models and compares them task by task. The loop (a later PR) uses it to decide whether a change goes to your review queue. You can use it today to check any change by hand.

It never touches the app you use. Both sides are binaries you name, run headless by the bench.

## Tiers

Each tier costs more than the last, and a run stops at the first tier that doesn't keep the candidate.

| Tier | Runs | Passes when |
| --- | --- | --- |
| 1 smoke | tasks 01, 03, 06, 09, 13, 20, once each | nothing regressed (it needn't prove a gain) |
| 2 full | every visible task × `--repeat` (default 3) | the candidate is better, and the sign test says it's likely real |
| 3 held-out | tier 2 plus the held-out tasks | the same, and the held-out set didn't get worse |

## How it judges

- **Per task, per model.** For each (model, task) pair it compares the candidate's pass rate with the baseline's. A higher rate is a win, lower is a loss, equal is a tie.
- **Cost metrics.** With `--metric seconds` or `tokens`, a task is a win when the candidate's median over its passing runs is at least 10% lower, and a loss when it is 10% higher. Tasks one side never passed don't count, and a candidate that passes fewer runs overall is rejected however cheap it is.
- **Sign test.** Wins against losses go through an exact two-sided binomial test. Ahead with p under 0.05 is "better, likely real" and kept. Ahead with p above that is "could be noise", and not kept. Behind with p under 0.05 is rejected.
- **Hard rejections** come first, whatever the count says: a task that passed every baseline run and no candidate run (a regression), or fewer passes on the held-out set.

Held-out tasks stay anonymous (`held-out-NN`) and their logs and answers are never written, so neither the loop nor a model can learn them. Keep that folder outside the repository, for example in the app's data folder.

## Cache

Each side's bench rows are saved in the `fitness_runs` table (migration v35), keyed by the binary's SHA-256, the model and its build (size and date from the backend, so a re-pulled model starts fresh), the tasks folder's hash, the held-out folder's hash, the tier and the repeat count. The baseline is measured once and reused for every candidate after it. `--no-cache` runs both sides again. When a side runs with a settings overlay (the tune lane, see [cycles](ratchet-cycle.md)), the overlay file's hash is part of its key too, and the row is marked in `fitness_runs.settings` (migration v37).

## Headless

```sh
outrein fitness --baseline ./outrein-main --candidate ./outrein-new \
  -m ollama::qwen4:latest -m ollama::qwen3.5:9b \
  --tier 3 --repeat 3 --held-out ~/outrein-held-out --bench ~/code/outrein
```

| Option | Default | Means |
| --- | --- | --- |
| `--baseline BIN` / `--candidate BIN` | required | the two builds |
| `-m, --model M` | required | repeat for more models |
| `--tier 1\|2\|3` | 2 | run tiers 1 up to this one |
| `--repeat K` | 3 | runs per task per side in tiers 2 and 3 |
| `--held-out DIR` | `OUTREIN_BENCH_HELD_OUT` | needed for tier 3 |
| `--bench DIR` | current folder, else the app's own | the bench folder, or a checkout that has `bench/`. Without one, the bench bundled with the app is used (`Outrein.app/Contents/Resources/bench`) |
| `--metric pass\|seconds\|tokens` | pass | what decides a task |
| `--no-cache` | off | measure both sides again |

The result lists each tier with both sides (cached or not), per-model stats, wins, losses, ties, p-value and regressions, then the verdict. The gate passes only when the last tier asked for ran and kept the candidate, so exit code 3 means "don't keep it". Node runs the bench (`OUTREIN_NODE` picks another node). On macOS the bench gets your login shell's PATH, so a Homebrew or nvm `node` is found even when the app was opened from Finder. Progress goes to stderr.

A full tier 3 run is slow: two models × 20 tasks × 3 repeats × 2 sides is 240 agent runs before the held-out set. The cache means the baseline half is usually free.
