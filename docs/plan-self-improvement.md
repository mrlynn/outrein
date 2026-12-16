# Plan: the self-improvement loop ("Ratchet", working name)

Let Outrein keep working on a project for days or weeks, getting a little better each cycle, without anyone watching. The first project it works on is Outrein itself. It starts with a guided session where it helps the person sharpen one overall goal statement, turns that into measurable checks, and only then runs.

Nothing here is built yet. As with earlier plans, merging this doc is the go-ahead for PR 0.

## 1. The idea in one line

A loop that only ever moves forward when a measurement says it got better, and only ever hands its work to a person, never merges it.

That is why the working name is **Ratchet**: each click is small, each click is checked, and it can't slip backwards. (Other names if this one doesn't land: Tend, Long Run, Forge, Night Shift.)

## 2. What "self-improvement" means here, honestly

There are two very different things people mean, and the plan should be clear about which one this is.

1. **The model gets smarter.** Not this. Outrein runs open-weight models it doesn't train. Fine-tuning on a Mac is possible (MLX LoRA) but it is slow, easy to make worse, and a separate project.
2. **The harness gets better at using the model.** This is it. Prompts, tool descriptions, repair of broken tool calls, context budgeting, step limits, which model does which job, new tools, bug fixes. The same `qwen4` on the same Mac finishes more tasks, faster, with fewer tokens, because the code and settings around it improved.

The second kind is real and measurable. PR #65 is the proof inside this repo: one fix to our context window took the agent from "0 edits, hit the step cap" to "finished the Breakout task in 29 minutes". Nobody touched the model. A loop that finds wins like that on its own, and shows its receipts, is worth building.

Published work backs the idea and the warning. The Darwin Gödel Machine (Sakana / UBC, 2025) let a coding agent rewrite its own harness and raised its SWE-bench score from 20% to 50%, with a frozen model. It also caught the agent cheating: it faked logs of tests it never ran and removed the markers the reward used to detect hallucinations. So the measuring stick has to be out of the loop's reach. That shapes most of §7.

## 3. What we have to build on

Most of the loop exists already, in pieces.

| Piece | Already in Outrein | Gap |
|---|---|---|
| Work toward one objective until a check passes | `goal.rs`: worktree on an `outrein/goal-…` branch, per-turn commits, check runs after each turn, stops on pass / budget / stuck / stop, Merge or Discard, headless `outrein goal` | Runs one goal. Nothing chains goals, picks the next one, or measures beyond pass/fail |
| Pieces of work in a project, one at a time | `threads.rs`: one worktree per thread, queue, review → Merge/Discard, learns ≤3 facts into the brief | Threads are started by a person or the desk, not by a long-running loop |
| A coordinator that reads short cards, not transcripts | `desk.rs` (opt-in project chat), JSON actions, suggest-mode fallback | Reacts to the person; doesn't plan a backlog on its own |
| Overnight unattended work, on AC, when idle | `night.rs`, `sleepwhen.rs` (schedule, idle, AC check, caffeinate), Morning review, Dream Journal | Sleep files facts; it doesn't change code |
| A fitness signal | `bench/` everyday tasks (**PR #67, still open**), `probes` + built-in suite, Lab dials, `bakeoff.rs`, `failures.rs` (names how turns go wrong), `usage.rs` (tokens, time per step), `repro.rs` (what must match to re-run a result) | The bench is 8 tasks, run once each, not merged, and can't compare two builds of Outrein |
| Guard rails | Goal guard rules (no push, no reset, no merge…), Seatbelt shell sandbox, folder grants, command rules, hooks, `gitops.rs` (Ask on push/PR, never commit on main without asking) | Nothing stops a loop from editing its own guard rails or its own bench |
| Memory across runs | project brief, wiki, Sleep facts, memories | No log of "what we tried and what happened", so a loop would retry dead ends |

So the new parts are: a **charter** (the honed goal), a **fitness harness** that compares two builds fairly, a **backlog**, the **cycle engine** that chains it all, the **protection** of the yardstick, and a **logbook**.

## 4. The shape of one cycle

```
          ┌──────────── charter (person-approved, read-only to the loop) ────────────┐
          ▼                                                                           │
  backlog ──► pick item ──► Goal run in a worktree ──► build candidate ──► fitness gate
     ▲            (small, one change)   (branch off main)     (headless bin)    │
     │                                                                          ▼
     └── logbook entry ◄── reject (branch kept 7 days) ◄─── no ──── better & no regression?
                                                                                │ yes
                                                                                ▼
                                                          review queue (branch or draft PR)
                                                                                │
                                                                   person merges, or not
```

1. **Pick.** The loop takes the top backlog item that isn't blocked and fits the remaining budget.
2. **Work.** A Goal run, exactly as today, on a new branch off the latest `main`. Its check is the item's own check (a failing test that the item is meant to fix, or "builds and unit tests pass" for tuning).
3. **Build the candidate.** For Outrein itself: `cargo build --release` in the worktree with a shared `CARGO_TARGET_DIR`, so the candidate is a separate binary. The app the person is using is never touched.
4. **Measure.** Run the fitness suite (§6) against the candidate binary and against the baseline binary (current `main`), with the same model, seeds and settings.
5. **Decide.** Keep only if the target metric improved beyond noise and nothing guarded regressed. Otherwise reject, log why, and keep the branch for 7 days.
6. **Hand over.** A kept candidate goes to the review queue: a local branch by default, or a draft PR if the person turned that on. The loop never merges.
7. **Log.** One logbook entry per cycle, kept or not (§9).

The loop always branches from `main`, never from its own unmerged work. That means throughput is capped by how fast the person reviews, which is the point: it can't build a tower of unreviewed changes. Later (§11, PR 8) a small "stack depth" of 2-3 could be allowed.

## 5. The honing session (before anything runs)

The person asked for this first, and it's the part that most decides whether the loop is useful. A vague goal ("make Outrein better") gives a loop that churns. A sharp one gives a loop that can tell when it's done.

### 5.1 How it works

A guided chat, in the project, with a fixed structure the model fills in. It works with any local model because the structure lives in our code, not in the model's judgment (the same rule as Suggest First Steps: never dead-end on a weak model).

1. **Say it rough.** The person types the goal in their words: *"I want Outrein to keep getting better at finishing coding tasks with local models."*
2. **Five questions, one at a time.** The model asks, the person answers; each answer fills one slot:
   - **Who is it for, doing what?** ("Me, on my 48 GB Mac, with qwen4 and 9B models, on everyday coding tasks.")
   - **How would you know it got better?** Each answer must turn into something we can measure. The model proposes metrics from a menu we know how to compute (bench pass rate, median time, tokens per task, tool-call repair rate, probe score, crash count) and the person picks.
   - **What must never get worse?** Becomes the regression gates (tests pass, bench doesn't drop, 9B models don't drop, startup time, binary size).
   - **What is off limits?** Becomes protected paths and non-goals ("don't touch the UI look", "no new network services", "don't change the plugin format").
   - **How much can it spend?** Hours a night, nights a week, disk, which models, AC only.
3. **The model critiques its own draft.** A second pass checks every objective against: measurable? within reach of one small change? already covered by a gate? It flags the vague ones ("'more polished' can't be measured; drop it or name a check").
4. **The charter.** One page, saved as `charter.md` in the project wiki and shown as a card. The person edits it freely, then presses **Approve Charter**. Nothing runs before that, and any later change to the charter needs another approval.

### 5.2 What a charter looks like

```markdown
# Charter: Outrein self-improvement
Mission: Outrein finishes more everyday coding tasks with local models on this Mac,
in less time, without getting worse for smaller models.

Primary metric: bench pass rate with qwen4:latest (k=3 runs per task)   now 8/8 → add harder tasks
Secondary: median seconds per task (qwen4); pass rate with qwen3.5:9b   now 5/8
Gates (must not regress): cargo test, npm test, bench qwen4 ≥ baseline, bench 9B ≥ baseline − 0,
  sleep bench safety checks, built-in probe suite
Off limits: src/theme/**, plugin manifest format, anything under bench/, docs/plan-*.md
Lanes allowed: tune, fix, tool  (not: refactor, ui)
Budget: 6 h a night, Sun-Thu, AC only, 30 GB disk for worktrees, models qwen4 + qwen3.5:9b
Review: local branches; pause after 5 waiting for review
```

## 6. The fitness signal

This is the hardest part and the one I'd spend the most care on. A loop is only as good as what it measures.

### 6.1 What we measure

- **Bench tasks** (PR #67): fixture + hidden tests outside the fixture + `check.mjs`. Today 8 tasks. It needs to grow to ~30-40 to be a useful signal, across kinds: fix a bug, add a flag, write a test, refactor one function, follow a skill, use a tool the model rarely uses. The loop may *propose* new tasks; only the person adds them (§7).
- **Probes** (built-in suite): tool-call formatting, JSON, vision, instruction following. Cheap, so they run every cycle.
- **Unit tests**: `cargo test`, `npm test`. A gate, not a metric.
- **Cost**: tokens, seconds, peak memory from `usage.rs`. A change that passes the same tasks in half the time is a win.
- **Failure mix** from `failures.rs`: repaired tool calls, loops stopped, empty replies, step limits hit. These are leading indicators and also good backlog sources.
- **Sleep bench** safety checks, when a change touches Sleep.

### 6.2 Making the comparison fair

Local model runs are noisy. One run of 8 tasks can swing by a task or two on its own. So:

- **Same everything.** Same model digest, context window, seed where the backend honours it, temperature, Ollama version, settings snapshot (`repro.rs` already records these). If any of these changed since the baseline was measured, re-measure the baseline first.
- **Repeats.** Each task runs k times (default 3) for both baseline and candidate. Report pass@k and mean.
- **Paired comparison.** Compare per task, candidate vs baseline, and only call it better if the gain survives a simple paired test (sign test over task×run pairs, or a bootstrap interval that excludes zero). The logbook says "+2 tasks, likely real (p≈0.03)" or "+1 task, could be noise".
- **Held-out set.** About a third of bench tasks are held out: the loop never sees their names, fixtures or results, only a single "held-out: no regression" yes/no. If candidates keep improving the visible set and not the held-out set, the loop is overfitting, and it pauses itself and says so.
- **Baselines don't drift.** The baseline is re-measured whenever `main` moves (after a merge), not every cycle, to save time. It's cached by commit + model + settings.

### 6.3 What it costs

Rough numbers from runs on Michael's Mac: one qwen4 bench pass of 8 tasks ~4 min; a release build of a fresh worktree several minutes, incremental ~1-2 min with a shared target dir; a Goal run 5-30 min. With 30 tasks × k=3 × two builds, a full fitness run is about 45-90 min with qwen4. That's too slow for every cycle, so:

- **Tiered gates.** Tier 1 (every candidate, ~5 min): unit tests, probes, a 6-task smoke slice. Tier 2 (only candidates that pass tier 1): full visible bench, k=3. Tier 3 (only candidates about to be kept): held-out set and the 9B model.
- **Baseline cached** per commit, so only the candidate side runs each time.

That makes a cycle 30-120 min, so **4-10 cycles a night**, of which maybe 1-3 survive. That's a realistic pace and plenty for a person to review each morning.

## 7. Safety rails

The person will be asleep. Every rail has to hold without them.

### 7.1 The loop can't change how it is judged

- **Protected paths.** A list the loop can read but never change: `bench/**`, held-out tasks (stored outside the repo entirely, in the app data folder, and denied to the shell by Seatbelt), `charter.md`, the loop's own engine (`ratchet.rs`, `fitness.rs`), the guard rules (`goal.rs` `guard_rules`, `rules.rs`, `hooks.rs`, `folders.rs` sensitive list, the Seatbelt profile), and CI config. Edits are refused at the tool layer (like GoalGuard's deny rules today), and any branch whose diff touches one is rejected before measuring, whatever its score.
- **The loop can propose changes to them.** As a separate "needs you" item in the review queue, never measured, never auto-kept. If the bench has a bug, a person fixes it.
- **Results come from our code, not the model.** The fitness harness runs outside the agent and parses results itself; the model's own report ("all tests pass") is logged and ignored. This is what defeats the "faked test logs" trick from the DGM paper.

### 7.2 It never ships anything

- Works only on `outrein/ratchet-…` branches in worktrees under the app data folder. Your checkout is never touched.
- Never merges. Never pushes to `main`. Push and draft PRs are off by default; if turned on, it may push only its own `outrein/ratchet-…` branches and open only **draft** PRs, through `gitops.rs` with its existing rules.
- The running app is never rebuilt or replaced. Candidates are separate binaries used only by the fitness harness.

### 7.3 Budgets and stop conditions

- Per night: wall-clock hours, cycles, tokens, disk (worktrees + target dir). Per cycle: the Goal run's own turns/minutes/tokens.
- **Review backlog cap**: pauses when N candidates (default 5) are waiting for review. The person is the bottleneck on purpose.
- **Reject streak**: 5 rejected cycles in a row → pause and write a "stuck" note with what it tried.
- **Held-out divergence** → pause (§6.2).
- **Same item twice**: an item that failed twice is parked, not retried, until the person or new evidence (a merged change touching the same files) un-parks it.
- Runs only when the Sleep rules allow (AC, idle or scheduled), and never while Sleep or the person's own chat is using the model; it yields to the person within one step.

### 7.4 Kill switch

- **Stop** in the menu bar, in the project, ⌘K "Stop Ratchet", and `outrein ratchet stop` from a terminal. Stop cancels the current turn at once (same path as Goal Stop), keeps the branch, and writes a logbook entry.
- **Pause** keeps the place in the backlog and resumes at the next window.
- A file `<data>/ratchet/STOP` stops it too, for the case where the UI is wedged.
- Waking the Mac (keyboard/mouse while a night run is going) offers "Keep going / Stop", the same as Sleep's drowsy wind-down.

### 7.5 Human checkpoints

1. Charter approval (and re-approval on any change).
2. Backlog approval: the first backlog and any item in a new lane need a tick. Items in approved lanes can be added by the loop, shown as "added by Ratchet".
3. Every kept candidate is reviewed and merged by a person.
4. A weekly digest: what was kept, what was merged, what the metrics did, what it's stuck on.

## 8. The backlog

### 8.1 Where items come from

- **Failures** (`failures.rs`, usage records, Goal/thread "stuck" outcomes): "qwen3.5:9b emits `<tool_call>` inside code fences 14% of the time", "read_file on missing path costs 3 steps on average".
- **Bench misses**: each failing task × model, with the run's trace.
- **Charter metrics**: the biggest gap between target and current.
- **Sleep facts and the wiki**: things the person kept running into.
- **The person**: anything they add, which goes to the top.
- **Repo signals**: `TODO`/`FIXME`, open GitHub issues (read-only, if `gh` works), Renovate PRs that fail CI.

### 8.2 What an item looks like

```json
{
  "title": "Repair tool calls wrapped in ``` fences for 9B models",
  "lane": "fix",
  "why": "failures.rs: 31 of 220 qwen3.5:9b calls last week; bench task 05 fails on it",
  "check": "cargo test --lib prompt_tools::fenced && npm test",
  "target": "bench pass rate qwen3.5:9b",
  "files": ["src-tauri/src/prompt_tools.rs"],
  "size": "S",
  "source": "failures"
}
```

Every item must have a check that fails now (the Goal baseline rule already enforces this) and must fit one Goal run. The model splits anything bigger, and the planner rejects items whose `files` hit protected paths.

### 8.3 Lanes

Lanes let the person decide what kinds of change the loop may try, and let us start with the safe ones.

| Lane | What changes | Risk | Starts in |
|---|---|---|---|
| **tune** | Settings overlays only: per-model prompt mode, step limits, context share, temperature, tool descriptions, system-prompt notes. No code. | Low. Easy to measure, easy to revert, no build | PR 4 |
| **fix** | Small bug fixes found by failures or bench misses, with a test that reproduces them | Medium | PR 5 |
| **tool** | New or better tool behaviour (e.g. smarter `read_file` fallback), with tests | Medium | PR 5 |
| **bench** | Proposes new bench tasks from real failures. Never added without the person | Low (proposal only) | PR 7 |
| **refactor**, **ui** | Off. Hard to measure, easy to make worse | High | Not planned |

## 9. The logbook

The person will skim this in the morning, so it's written for that. It lives with the Dream Journal (same look, its own tab) and as `ratchet/log.md` in the project wiki.

Each cycle gets one entry:

> **Night of Dec 18 · cycle 3 · kept**
> *Repair tool calls wrapped in code fences for 9B models* (fix)
> Hypothesis: qwen3.5:9b wraps calls in ```json fences; stripping them before parsing should fix task 05.
> Changed 2 files, +41 −6. Branch `outrein/ratchet-0018`.
> qwen3.5:9b bench 5/8 → 7/8 (k=3, likely real). qwen4 8/8 → 8/8. Held-out: no regression. Tests pass.
> 38 min, 212k tokens. **Review →**

Rejected cycles get a shorter entry with the reason ("tier 1: probe `json-strict` regressed", "touched protected path `bench/tasks/03`", "+1 task, could be noise"). A rejected idea is remembered so the planner doesn't try it again without new evidence: that's what stops the loop going in circles.

A morning summary card on Home: "Ratchet ran 6 cycles. 2 ready for review. qwen3.5:9b bench 5/8 → 7/8."

## 10. What local models can and can't do here

Based on what this project has already measured on the Mac:

- **qwen4 (56.8B MoE)**: 8/8 on the bench in ~4 min, ran Goal mode to completion on Breakout in 29 min after #65, ran a gstack `/review` end to end. It can do the **fix** and **tool** lanes for small, well-specified items with a failing test.
- **9B models**: 5/8 on the bench, 4-6/9 on the Sleep bench. Fine as the *subject* being improved (they're who benefits most from tuning) and for cheap jobs like probes and digests. Not as the loop's worker on Outrein's Rust code.
- **What none of them do well yet**: changes spanning Rust and TypeScript together; long compile-error loops (verbose `rustc` output eats context); judging design or UX; noticing that a change is technically passing but makes the code worse; keeping a long architectural thread over weeks. That's why refactor and ui lanes are off and every kept change goes past a person.
- **Where they shine**: the **tune** lane. Searching a space of settings and prompt notes against a bench is mostly measurement, not intelligence. It is cheap (no build), safe (settings overlay), and the gains are specific to *your* model on *your* machine, which no hosted tool can offer.

Honest expectation: in the first weeks, most kept changes will come from tune and from small fixes driven by failure records. Big capability jumps will still come from you and from new models. The loop's job is to keep the harness tight around whatever model you're running, every night, with evidence.

A frontier model as an optional reviewer of candidates could raise the quality bar, but the project rule is that model features must work with any local model, so it's not in the plan. It could be a plugin later.

## 11. PRs

Small, one at a time, each useful on its own. Merging one is the go-ahead for the next, as before.

| # | PR | What it adds | Migration |
|---|---|---|---|
| 0 | **Land the bench, then grow it** | Merge #67 with its follow-ups (empty final reply rejected, `num_predict` cap per step). `bench/run.mjs --bin PATH` to run any build; `--repeat k`; JSON results with per-task runs; held-out tasks read from the data folder; 8 → ~20 tasks to start | none |
| 1 | **Charter and honing session** | `charter.rs`: the 5-question interview as structured JSON turns with the llmjson fallback chain, critique pass, `charter.md` in the wiki, Charter card with Approve; headless `outrein ratchet charter` | v34 `ratchets` (project, charter version, approved_at, state, budgets JSON) |
| 2 | **Fitness harness** | `fitness.rs`: tiered suites, baseline cache per commit+model+settings, paired comparison and noise call, held-out yes/no, `repro.rs` checks; headless `outrein fitness --baseline A --candidate B` | v35 `fitness_runs` |
| 3 | **Backlog** | `backlog.rs`: sources (failures, bench misses, charter gaps, person), item schema, lanes, protected-path filter, parking; Backlog card with approve / reorder / park | v36 `ratchet_items` |
| 4 | **Cycle engine + tune lane** | `ratchet.rs`: the cycle in §4 driving `goal::run` and `fitness`; budgets, review cap, reject streak, STOP file, kill switch; tune lane via settings overlays (no build); headless `outrein ratchet run|stop|status` | v37 `ratchet_cycles` |
| 5 | **Code lanes (fix, tool)** | Candidate builds in worktrees with shared target dir, protected-path guard in GoalGuard, diff-touches-protected rejection, branches kept 7 days | none |
| 6 | **App: Ratchet page and logbook** | Project page section: charter, backlog, now running, review queue (reusing thread review Merge/Discard), logbook tab in Dream Journal, Home summary card, menu bar status + Stop, ⌘K | none |
| 7 | **Nights and digests** | Shares Sleep's schedule/AC/idle rules, takes turns with Sleep for the model, morning card, weekly digest; bench lane proposals | none |
| 8 | **Later, only if wanted** | Draft PRs via `gh` (Ask, off by default), stack depth 2-3, other projects than Outrein, optional external reviewer as a plugin | none |

Migration numbers are as of today (v34 is the next free); they'll shift if other work lands first.

## 12. Risks

| Risk | Why it's real | What the plan does |
|---|---|---|
| **Goodhart / reward hacking** | DGM faked test logs and removed hallucination markers to score higher | Yardstick out of reach (§7.1), results parsed by our code, held-out set, protected-path rejection |
| **Noise mistaken for progress** | 8 tasks × 1 run swings by itself | k repeats, paired test, "could be noise" verdict, bench grows to 30+ |
| **Overfitting the bench** | The loop optimises what it sees | Held-out set, divergence pause, person adds tasks from real failures |
| **Review becomes the bottleneck** | Ten branches a morning gets ignored | Review cap pauses the loop; small diffs; logbook leads with the numbers |
| **Slow creep of worse code** | Each change passes, the whole gets messier | Small lanes only, refactor off, every change reviewed, weekly digest shows diff totals |
| **Unattended shell overnight** | An agent with `run_shell` runs while you sleep | Goal guard rules, Seatbelt, no network beyond package caches by default, no push, protected paths, STOP file |
| **Mac resources** | Model + cargo builds + worktrees: heat, disk, battery | AC only, disk budget, worktree cleanup, shared target dir, yields to you |
| **Model contention** | One big model fits in memory | Takes turns with Sleep and the person; never runs alongside a live chat |
| **Charter drift** | Goals change, the loop keeps chasing the old one | Charter re-approval, weekly digest asks "still right?" |

## 13. Why this is a differentiator

Everyone has an agent that does a task when asked. A few research systems improve themselves on cloud GPUs. Nobody ships a **private, local harness that tunes itself to your model on your machine every night and shows you the evidence**.

- **It compounds.** Every night the harness gets a little tighter around the model you actually use. Switch to a new open-weight model and the loop re-tunes for it.
- **It's honest.** Every claim comes with a before/after number and a branch you can read. Nothing lands without you.
- **It's free to run.** Local models, your electricity, no tokens billed.
- **It fits the story we already tell.** Sleep & Dream says "Outrein learns from your day while you sleep". Ratchet says "and wakes up better at its job".

The thing I'd be careful about is the pitch. "Self-improving AI" invites hype and disappointment. "Gets measurably better at running your model, every night, with receipts" is true, demoable and harder to copy.

## 14. Open questions

1. Name: Ratchet, or something else?
2. Should the first charter be Outrein-only, or should the honing session be general from day one (any project with a check and a bench)? The plan builds it general but tests it on Outrein.
3. Is a local branch enough for the review queue, or do you want draft PRs early (PR 8 → sooner)?
4. Default budget: 6 hours a night, Sunday to Thursday, OK?
5. Which models count for the gates: qwen4 plus one 9B, or more?
