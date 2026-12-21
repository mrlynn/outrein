# Ratchet: the charter

Ratchet lets Outrein keep improving a project at night, one small change at a time, with every change waiting for your review. The plan is in `docs/plan-self-improvement.md`. This page covers the first piece: the **charter**, which says what it works toward and the rules it works under. Nothing runs until you approve one. The loop that runs on it comes in a later update.

## Honing the goal

Open a project and find the **Ratchet** card.

1. **Say it roughly.** For example: *"Outrein keeps getting better at finishing coding tasks with the local models I run."* Press **Hone the Goal**.
2. **Five questions, one at a time.** Who it's for, how you'd know it got better, what must never get worse, what's off limits, and how much it can spend. Each question has suggested answers. The project's model writes them from your goal and the project folder; without a model, you get plain defaults. Click a suggestion or write your own. **Back** and **Next** move between questions, and every answer is saved as you go.
3. **Draft the Charter.** The model turns your answers into a charter and notes anything vague. If its reply can't be used, even after one repair turn, the charter is written from your answers alone, and the card says so.
4. **Check, edit, approve.** **Edit…** changes any part: mission, metrics, gates, off-limits paths, lanes, budget and review. **Approve Charter** works only when nothing blocks it. A change after approval needs approving again.

## What the app checks (not the model)

| Blocks approval | Only a note |
| --- | --- |
| No mission | The mission says "better" without a metric |
| No metric, or one Outrein can't measure | No held-out check |
| A per-model metric with no model | A metric's model isn't in the budget |
| No gate (something that must never get worse) | More than 10 hours a night |
| No lane, or a lane that isn't offered (`refactor`, `ui`) | Under 5 GB of disk |
| No model, no hours, or no nights | More than 10 changes waiting for review |
| Pausing after 0 changes waiting | |

**Metrics** come from a fixed list the fitness harness can compute: bench pass rate, held-out pass rate, median time per task, tokens per task, probe score, tool-call repairs, unit tests, and Sleep bench safety. One metric is **primary**: a kept change must improve it.

**Lanes** are the kinds of change it may try: `tune` (settings only, no code), `fix` (small bug fixes with a test), `tool` (better tool behaviour, with tests) and `bench` (proposes new bench tasks; you add them).

**Always off limits**, whatever the charter says: `bench/**`, the charter and loop code (`charter.rs`, `ratchet*.rs`, `fitness*.rs`), the guard rails (`rules.rs`, `hooks.rs`, `folders.rs`) and `.github/**`. The loop must never change how it is judged.

## Where it lives

The charter is saved in the app's database (`ratchets` table, migration v34). When the project has a wiki, a copy goes to `pages/ratchet/charter.md` for reading. The app rewrites that page on every change, so editing it there changes nothing. That's on purpose: a chat, or the loop itself, can't rewrite the charter through the wiki.

## Headless

```sh
# Ask on the terminal (Enter takes the first suggestion, a number picks one)
outrein ratchet charter "My Project" -m ollama::qwen4:latest

# Scripted: {"rough": "...", "answers": ["...", "...", "...", "...", "..."]}
outrein ratchet charter "My Project" --answers answers.json --approve

outrein ratchet show "My Project"      # state, flags, charter and its Markdown
outrein ratchet approve "My Project"
outrein ratchet reset "My Project"
```

In a project that isn't an Outrein checkout, the charter is measured by the project's own commands instead: see [Ratchet on your own project](ratchet-project.md).

Next: [fitness](fitness.md), how a candidate build is judged against the current one, the [backlog](backlog.md), what the loop may try, and [cycles](ratchet-cycle.md), how it tries them.
