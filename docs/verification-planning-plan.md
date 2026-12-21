# Generation recovery and verification planning

The correct Click repair passed selected tests, then kept running overlapping subsets until the repetition guard stopped it. The configured full acceptance check was never invoked: it only runs after a final answer, while the hard-stop branch exits earlier. Context compaction also removed older workflow evidence. Profile instructions inaccurately described the check as running after edits rather than after a final answer.

## Existing flows and minimum scope

Reuse the existing verification command, permissions/review flow, answer-file input, failure retries, completion tracker, repetition detector, and shared generation-recovery allowance. Add app-owned handoff state in verify.rs, not another agent or evaluator. With a configured check, request a final answer after two successful post-edit shell calls or repeated successful post-edit work; these are scheduling signals, never acceptance evidence. Reserve the last two normal model steps for a final-answer/check handoff before the hard limit. Every handoff uses a real model answer, with tools disabled for that step; empty answers, unexecuted native markup, and attempted calls cannot pass through it. Failed checks reopen normal work within the original remaining budget and retry count. Cancellation, hard stops, malformed responses, and staged-edit review retain their existing gates.

The previous recovery nudge requested a small step but still granted the entire 8,192-token output ceiling. Cap the single recovery response at 2,048 tokens or the user's lower limit, restoring the normal ceiling immediately afterward. OMLX buffers native envelopes, so a client cannot detect hidden intra-envelope repetition before the backend emits it. This change bounds recovery cost rather than claiming to eliminate every initial generation loop.

## Test flow

```text
working -> edit -> successful diagnostics / repeated work -> answer handoff
working -> two steps left -------------------------------> answer handoff
                 handoff: no tools, actual final answer
                     | invalid / empty / cancelled -> incomplete / cancelled
                     v
           existing review + configured acceptance
                | pass -> verified completion
                | fail -> repair, same step/time/retry budgets
                | denied -> blocked, never verified

capped / malformed response -> one recovery <= 2,048 tokens
                                  | valid -> restore normal output ceiling
                                  | repeats / cap / deadline -> existing stop
```

Regression contracts must cover the successful-subset loop, a public check that rejects a superficially passing result, bounded repair, answer-dependent checks, no-check behavior, ignored handoff calls/markup, cancellation, staged-edit approval/rejection, shared step limits, and transient recovery ceilings on both backends. Unit tests cover planner reset, repeat/read/failed-command distinctions, and markup quoting. No runtime evidence is promoted to private acceptance evidence.

## NOT in scope

- Changes to acceptance fixtures, commands, or private oracles: would invalidate comparison.
- Increasing model/context/output ceilings, time limits, steps, or check retries: preserve the baseline limits.
- Editing OMLX or reconstructing missing XML/arguments: unsafe and unnecessary for the handoff fix.
- Redesigning context summaries or UI: retain as separate findings.

No repository TODOS.md, CLAUDE.md, or AGENTS.md was found. Six runtime/test files are sufficient; no service or dependency is needed. Qualification reuses all ten fixed attempts, retaining the async quarantine and all failures. These are regression cases, not new holdouts. Compare against the preceding 0/8 eligible result and the original baseline; freeze the candidate before inference. Use the direct OMLX endpoint for scoring, avoiding the prior diagnostic proxy's cancellation delay. Scope and eval requirements are already authorized by the user; routine implementation choices use the review skill's obvious-fix escape hatch.
