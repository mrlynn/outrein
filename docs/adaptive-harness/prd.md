# PRD: The adaptive harness

> How Outrein can use what it already knows about each local model to set itself up for that model, catch stuck turns in every chat, and show its choices in plain words.

- **Status:** In progress. Phase 1 is built: see [the guard](guard.md).
- **For:** Michael Lynn
- **Date:** December 22, 2026
- **Based on:** Outrein main at commit `bbeddc1` (design pass, PR #35, merged)

## Contents

- [In one paragraph](#in-one-paragraph)
- [The problem, and why now](#the-problem-and-why-now)
- [Who it's for](#who-its-for)
- [Goals and non-goals](#goals-and-non-goals)
- [How it works today](#how-it-works-today)
- [The proposed experience](#the-proposed-experience)
- [How the loop works](#how-the-loop-works)
- [Requirements, part by part](#requirements-part-by-part)
- [Data model changes](#data-model-changes)
- [Rollout in one-PR steps](#rollout-in-one-pr-steps)
- [How we measure success](#how-we-measure-success)
- [Risks](#risks)
- [Open questions](#open-questions)

## In one paragraph

Outrein already measures each local model: its fingerprint, the probe suite, the recall map and the failures it records in Runs. Today those results mostly teach the person. They rarely change how the harness treats that model. The adaptive harness closes that loop. It reads a model's measurements and sets the harness dials to match: how the model calls tools, how plain the instructions are, how much context to use, how many tools to offer, and the sampling defaults. It also watches every chat for loops and stalls, and when a model gets stuck it stops calmly and offers clear next steps. Every choice is shown in plain words, and the person can override any of it.

## The problem, and why now

- Small local models differ a lot. One follows instructions well but fumbles tool calls. Another calls tools fine but loses facts in a long chat. Outrein treats most of them the same way.
- The tuning knobs already exist, but the person has to find and set them. Most people won't know which knob helps their model, and shouldn't need to.
- When a model gets stuck, it can repeat itself. The poetry recipe did this with "Scan meter the lines" over and over. That fix only covers recipes.
- Outrein is built around learning how models behave. The next step is to let that learning help the model, not only the reader.
- Why now: the measurement tools are done, the recipe loop fix gave us a working guard to generalize, and the design pass (PR #35) gave every screen one shared look to build the new panels on.

## Who it's for

- People running small open-weight models on a Mac who want them to feel more capable without learning harness settings.
- Curious tinkerers who like seeing why a setting was chosen and comparing before and after in the Lab.
- Michael, who wants an intelligent, beautiful, free local harness and shouldn't have to count or judge numbers himself.

## Goals and non-goals

**Goals**

1. Set each model's harness dials from its own measurements, automatically.
2. Explain every choice in plain words, with a way to change or undo it.
3. Stop stuck turns in every chat, not only recipes, and leave the person with useful choices.
4. Give weaker models an optional check of their answer before it's shown.
5. Offer a handoff to a bigger installed model when a task is beyond the small one's measured ability.
6. Let real failures and Lab results improve the profile over time, always with the person's OK.
7. Prove each step with Outrein's own probes and Lab, before and after, on the same models.

**Non-goals**

- No cloud models and no data leaving the Mac.
- No training or fine-tuning of models. Only harness settings change.
- No hidden changes. The harness never changes a setting the person set by hand.
- No new benchmark claims. Success is measured on this Mac, with this person's models.
- No redesign of screens beyond the new panels and notices, which use the shared design system.

## How it works today

What the code on main does now, and where each part lives.

- **Fingerprint.** Each axis is the mean of local probe scores, and long context also uses the recall map. An axis with no samples stays empty, and one sample is drawn dashed, so confidence is visible. It's computed on read, not stored as its own table. Code: `src-tauri/src/fingerprint.rs`, with recall runs in the `recall_runs` table.
- **Probes and quick check.** The probe suite covers tool calling, instruction following, reasoning, coding, needle-in-haystack, structured output, refusal, verbosity, latency and speed (`src-tauri/src/probes.rs`). Discover already offers a quick check of eight probes (`src/discover/QuickCheck.tsx`).
- **Per-model settings.** Context window, temperature, thinking, top_p, top_k, seed and num_predict are stored per model as settings keys (`src-tauri/src/context.rs`). The window is picked automatically from the model's limit and the Mac's memory when nobody chose one.
- **Tool-calling mode.** Each model has a mode: Auto, Native, or Prompt (`src-tauri/src/agent.rs`, `ToolMode`). Auto falls back to prompt-based calling, where tools are described in the system prompt and `<tool_call>` blocks are parsed (`src-tauri/src/prompt_tools.rs`), when a server says it has no native tools. There is no grammar-constrained tool calling today.
- **Per-model note.** A short note for one model can be added to its system prompt (`model_note` in `context.rs`). Ratchet's tune lane can propose one, and it waits for review (`src-tauri/src/ratchet.rs`).
- **System prompt.** Built in `agent::system_prompt` with the workspace, work notes and trust notes, then the model note, the profile prompt, plan or review notes, and prompt-mode tool instructions (`agent.rs`). The prompt budget is split per layer against the window (`src-tauri/src/budget.rs`), and long chats are compacted (`src-tauri/src/compact.rs`).
- **The agent loop.** Stream a reply, run the tools it asks for after approval, feed results back, and repeat until it answers (`agent.rs`). By default there's no step limit in the app; Goal mode and headless runs keep one (`src-tauri/src/steplimit.rs`).
- **Loop guards.** A general guard, `Repeats`, counts the same call with the same result. It warns on the second repeat and stops on the fourth, then asks for a Done, Left to do and Next summary. The recipe guard, `RecipeTurn`, also catches near-identical calls, caps repeated use of one tool and meter scans, and caps total tool calls per recipe turn. Empty replies and replies cut off at the output limit already get a nudge.
- **Fast and heavy routing.** A profile can name a fast and a heavy model (`src-tauri/src/router.rs`). Planning and read-only exploring stay on the fast model. Edits, the step after exploring, retries after a failure, and carrying out an approved plan go to the heavy model. The person sets the pair by hand.
- **Failures in Runs.** Repairs are classified as invalid JSON, unknown tool, bad arguments, truncated, repetition loop, or ignored instructions. Each keeps the raw text, the first bad character, what was expected, what was sent back, and whether a later turn recovered (`src-tauri/src/failures.rs`, `src-tauri/src/trace.rs`, `src/components/FailureAtlas.tsx`).
- **Lab.** A harness A/B test runs one model with two variants that differ in one dial, repeated, and says whether the gap is bigger than the noise (`src-tauri/src/lab.rs`). Dials include system prompt, tool mode, schema verbosity, sampling, context size, thinking, plan first, subagent and skill.
- **Verify.** A profile can set a verify command that checks the work, and a handoff step asks the model to wrap up when it stalls (`src-tauri/src/verify.rs`).

> **What this means.** Most of the parts exist. The gap is the connection: nothing turns a fingerprint into settings, the strongest loop guard only runs in recipes, and failures are shown but never fed back.

## The proposed experience

Calm, plain, and easy to undo. Built on the shared design system in [`docs/design/system.md`](../design/system.md).

1. **A "Tuned for this model" panel on the model page.** A quiet card lists each dial in plain words, such as "Tools: described in the prompt, because this model missed native calls in its probes." Each row shows Auto or Custom, and a Change link.
2. **A small chip in chat.** Next to the model name, a chip says "Tuned". Clicking it opens the same list, so the person sees what's in effect without leaving the chat.
3. **Unmeasured models get safe defaults.** The panel says "Not measured yet" and offers "Run a quick check", which reuses the eight-probe quick check.
4. **A calm stop when a turn gets stuck.** Instead of spinning, the chat shows a short note: "I stopped because the same step kept repeating." Under it are buttons: Try again with a hint, Use a stronger model, Break it into smaller steps, Keep the best answer.
5. **An optional self-check.** For weaker models, the model quietly checks its draft against the request before answering. If it fixes something, a small note says so.
6. **A suggested handoff.** When a task looks beyond the small model, a gentle card offers to continue with a bigger installed model. Nothing switches without a yes.
7. **Suggestions from real use.** When Runs failures or Lab results point to a better setting, the panel shows a suggestion with its evidence and Accept and Dismiss.

Design rules for all of this: one card style, plain sentences, no scores shown as bare numbers, confidence said in words ("measured once", "measured several times"), and light and dark screenshots in every PR.

## How the loop works

```mermaid
flowchart TD
    measure["Measure<br/>Fingerprint, probes, recall map, quick check"]
    tune["Tune the profile<br/>Rules turn measurements into dials, with reasons"]
    turn["Run the turn<br/>The agent loop uses the tuned dials"]
    guard{"Stuck?<br/>Loop and stall guard watches every step"}
    recover["Stop calmly<br/>Offer plain recovery choices"]
    check["Self-check<br/>Optional, before the final answer"]
    answer(["Answer"])
    learn["Learn<br/>Runs failures and Lab results suggest changes"]

    measure --> tune
    tune --> turn
    turn --> guard
    guard -- yes --> recover
    guard -- no --> check
    recover --> answer
    check --> answer
    answer -.-> learn
    learn -. with your OK .-> tune
```

## Requirements, part by part

### Part 1. Auto-tuned model profile

- A pure function in Rust turns a fingerprint, recall map and server abilities into a tuned profile. Same inputs, same result, so it's easy to test.
- Measure native and prompt-based tool calls separately first. The fingerprint used to be the only tools score, and it only ever tried native calls.
- Tool-call format: native when the tools axis is solid; prompt-based when native calls fail; a schema-constrained reply only when the server supports it. Today no server path does grammar-constrained tool calls, so this is a later option, checked per server.
- Prompt style: weaker instruction following gets a shorter prompt with fewer, more direct rules, sent through the existing model note.
- Context budget: keep the working context under the length where the recall map shows the model starts losing facts, and compact earlier.
- Tool set: weaker tool callers see fewer tools, the ones the task needs, using the profile allow-list idea and the schema verbosity dial.
- Sampling: defaults suited to tool work, such as lower temperature, only when the person hasn't set their own.
- Each dial carries a plain reason and the evidence behind it, including how many samples.
- Low confidence (one sample, drawn dashed today) never makes a strong change. It picks the safe default.
- A dial the person set by hand is never changed. It's marked Custom.
- Unmeasured models get safe defaults and the quick-check offer.

### Part 2. Global loop and stall guard

- Runs in every chat, recipe, goal and headless run, built from `Repeats` and `RecipeTurn` in `steplimit.rs`.
- Detects repeated identical calls, near-identical calls, one tool used again and again, cycles with no new result, bursts of malformed-call repairs, and replies that run on to the output limit again and again.
- Warns the model first with a short note, as `Repeats` does today, then stops the turn if it continues.
- On stop, tools are turned off for one last step, and the model summarizes what it did and what's left.
- The chat shows one calm note with recovery buttons: Try again with a hint, Use a stronger model, Break it into smaller steps, Keep the best answer.
- Recipes keep their own notices and work surface behavior.
- Every stop is recorded in Runs with the reason.

### Part 3. Self-check before the final answer

- Optional, set per model profile, and on by default only for models whose measurements suggest it helps.
- One extra short step: the model compares its draft to the request and the tool results, and fixes clear mistakes.
- At most one check per answer, so it can't loop.
- Skipped when a profile's verify command already checks the work.
- The extra time is shown in Runs.

### Part 4. Handoff to a bigger model

- Builds on `router.rs` and the fast and heavy pair on profiles.
- Suggests a handoff when the task needs an ability the small model measured as weak, or after the guard stops a turn.
- Picks the bigger model from installed models using their fingerprints and whether they fit in memory.
- Always asks first in chat. Goal mode and headless runs follow a setting.
- The handoff is shown in the chat and in Runs with the reason.

### Part 5. Learning loop

- Looks at repairs in Runs per model: which failures repeat, and whether retries recovered.
- Looks at Lab results that compared dials.
- Turns repeated patterns into suggestions, such as "Prompt-based tools failed less for this model."
- Builds on Ratchet, which already collects repairs and tunes these settings. Suggestions go in one list shared with it.
- Suggestions wait for Accept. Nothing changes on its own.
- Works alongside Ratchet's model note tuning rather than duplicating it.

## Data model changes

Proposed. Each phase adds only what it needs, in a new SQLite migration.

| Change | What it holds |
| --- | --- |
| New table `model_tuning` | One row per model: the tuned dials, the reason for each, the evidence, when it was computed, and which fingerprint it came from. |
| New settings per model | Overrides the person sets, and an on or off switch for tuning, self-check and handoff suggestions. |
| Trace steps | A new note kind for guard stops, self-checks and handoffs, saved in the existing `harness_traces` steps. |
| Ratchet's existing `ratchet_items` | Suggestions from failures and Lab results, with evidence. No second suggestions table. |

Existing per-model settings keys stay as they are. A tuned value is used only when no saved value exists, so upgrades never change what a person already chose.

## Rollout in one-PR steps

One PR per step off main. Each includes light and dark screenshots, a README update, and passing CI including macOS.

1. **Phase 1. Global loop and stall guard with recovery.** Done when: repeated, near-identical and no-progress loops stop in plain chats as well as recipes; repair bursts and runaway replies are caught; the stop note offers the recovery buttons; recipes behave as before; Runs records each stop; tests cover each kind of loop.
2. **Phase 2. Auto-tuned profile from the fingerprint.** Done when: a measured model gets dials with plain reasons; hand-set dials stay Custom; low-confidence axes pick safe defaults; unmeasured models get defaults and the quick-check offer; the model page shows the Tuned for this model panel and chat shows the chip; any dial can be changed or reset.
3. **Phase 3. Optional self-check.** Done when: the check runs at most once per answer, only when the profile allows it, skips when a verify command exists, shows in Runs, and can be turned off.
4. **Phase 4. Handoff to a bigger model.** Done when: a suggestion appears only when measurements or a guard stop justify it, names a bigger installed model that fits, waits for a yes, and is recorded in Runs.
5. **Phase 5. Learning loop.** Done when: repeated failures or Lab results produce a suggestion with its evidence, Accept applies it as a Custom or tuned dial, Dismiss keeps it away, and nothing changes without Accept.

## How we measure success

Each phase is measured on this Mac with the same models, before and after, using tools Outrein already has. No outside benchmarks are claimed.

- Lab A/B: one model, tuning off against tuning on, repeated, using the Lab's own check of whether the gap is bigger than the noise.
- Probes: the tool-calling, instruction and structured-output probes, before and after.
- Stuck turns: how often the guard stops a turn, and how often Runs shows a repetition loop, before and after.
- Repairs: how often tool calls need repair, from the Failures view.
- Saved experiment cards record the model, settings and machine, so a result can be re-run.

> **Proposed targets, not measured results.** For small models, we'd like fewer guard stops and fewer repairs with tuning on, and probe results that are no worse. We'd also like no slowdown a person would notice on strong models. The exact bar should be set after a first Lab run gives a baseline.

## Risks

- A wrong tune could make a model worse. Mitigation: safe defaults, low-confidence axes change nothing bold, and one-click reset.
- Measurements can be thin. One probe run is not proof. Mitigation: show confidence in words and lean on safe defaults.
- The guard could stop real work, such as polling a build. Mitigation: `Repeats` already ignores a call whose result changed; keep that rule and test it.
- Self-check and handoff cost time and memory. Mitigation: optional, limited to once, and handoff only with a yes.
- Loading a bigger model can be slow or not fit. Mitigation: check memory fit first and say so.
- More notices could clutter the chat. Mitigation: quiet notes, one per event, using the shared design system.
- Overlap with Ratchet's tuning could confuse. Mitigation: one place to see suggestions, and clear wording.

## Decisions

Agreed on 2026-12-22, answering the questions this document first left open.

1. Tuning is on by default once a model has been measured, with a switch for each model.
2. Use a stronger model ships in Phase 1. It judges size by the model's file until Phase 4.
3. Schema-constrained tool calls wait for a check of each server.
4. Recipes use the tuned settings and keep their own limits.
5. Suggestions go in one list shared with Ratchet.
