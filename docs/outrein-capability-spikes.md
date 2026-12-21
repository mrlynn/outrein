# Outrein: capability assessment and feature spikes

20 December 2026. Initial discovery, proposed priorities; not an implementation commitment.

Follow-up: spikes 1–2 now have implementation findings, live server checks, reproducible measurements and two adapter fixes. See the [current findings and measurements](outrein-spikes-1-2-results.md) and [machine-readable evidence](outrein-spikes-1-2-evidence.json). The proposal below is retained as the original discovery snapshot; its statements about checks not yet run and changes not yet made describe that earlier stage.

## Product direction

Outrein is a local assistant that carries work from intent to a reviewable result, remembers the project, and shows the evidence behind what it did. Its artistic interface should make that process understandable and pleasurable. The strongest differentiation is the combination of local execution, persistent project knowledge, visible evidence, and measurable improvement on the user's own machine.

Two flagship journeys should guide decisions:

- Developer: give Outrein an issue; receive a focused patch, independently checked behavior, and a clear review.
- Knowledge worker: give Outrein a folder of material; receive an accurate, cited brief or analysis, with uncertainties and a reusable project memory.

## Evidence and limits

Reviewed README, goal/wiki/computer-use/folder/bench/fitness/backlog documentation, the saved benchmark results, recent commit subjects, and selected frontend API implementations located through TypeScript LSP. API bindings confirm integration surfaces, not successful backend execution. No live model, UI, backend test suite, or OMLX interoperability test was run. Rust LSP was not available on PATH. Treat undocumented absences as questions to investigate, not confirmed missing features. Existing design documents can contain unverified market claims; none are needed for these recommendations.

The saved baseline is eight tasks on an earlier binary: qwen4:latest 8/8, qwen3.5:9b 5/8, qwen3:8b 0/8. This is historical, single-suite evidence, not a current quality score or a general ranking of those models. The bench documentation describes 20 tasks and explicitly says tasks 09–20 lack that baseline. Its default execution disables memory, skills, subagents, web search, image generation and MCP, so it does not establish full-product reliability.

## What already exists

| Area | Evidence | Implication |
| --- | --- | --- |
| Local inference | README: Ollama and OpenAI-compatible backends, model settings, VRAM/loading hints | Reuse adapters; validate OMLX explicitly. |
| Agent execution | README: tools, permissions, context budgeting, repair behavior, profiles, MCP, traces | Improve task completion within this harness. |
| Developer delivery | docs/goal.md: worktrees, baseline check, planning, budgets, progress, merge/discard; API goal bindings | Harden the complete issue-to-review journey. |
| Review and recovery | README: staged changesets, checkpoints, verification | Reuse review rather than introducing another edit pipeline. |
| Project knowledge | docs/wiki.md: source ingestion including PDF extraction, index, read/search/write, lint; API wiki bindings | Build evidence quality and freshness atop the wiki. |
| Coordination | API: project threads, desk decisions, queued work, merge/discard | Assess these flows before proposing new orchestration. |
| Background synthesis | API: sleep decisions, undo, held material, settings | Audit lifecycle and knowledge integrity before expanding autonomy. |
| Improvement | docs/fitness.md and backlog.md, Ratchet API | Reuse fitness and trace evidence; broaden evaluation coverage. |
| Desktop action | docs/computer-use.md: accessibility, screenshots, grounding, app grants, takeover | Already a capability; measure bounded workflows before adding reach. |
| Extensibility and creation | README and API: skills, plugins, MCP, image tooling | Prefer dependable integrations over a larger tool count. |

## Scope challenge

The minimum useful next investment is a fresh baseline plus two excellent vertical journeys, not a replacement architecture. Reuse the shared runtime, project wiki, worktree goals, review surfaces and fitness tooling. Do not assume the README's learning-workbench positioning is the desired main product: its opening currently emphasizes learning how harnesses and models behave, while the proposed direction emphasizes completing work.

Each spike should be a small experiment that retires one uncertainty. If it requires more than eight files or two new services, split discovery from implementation and challenge the design. These are timeboxes, not delivery estimates.

## Proposed spike sequence

### 1. Establish the real capability baseline — 2–3 days

Question: which user outcomes reliably finish on supported machines and models today?

Reuse bench, headless runtime, traces and fitness. Re-run all 20 tasks on a pinned current binary with repeated runs and model digests. Add a separate integration track with project context, skills and MCP enabled, plus knowledge-worker fixtures. Keep held-out material outside the repository and unavailable to tuning.

Deliver: a matrix of completion rate, false success, interventions, elapsed time, tokens and failure categories. Record hardware, backend/version, model/quantization, settings and cold/warm state. Self-test checks against both broken fixtures and reference solutions. Do not equate a passing command with correct task completion.

Exit: reproducible baseline and three largest observed failure classes. This spike blocks reliability claims and broad self-improvement expansion.

### 2. Ollama and OMLX capability negotiation — 2–3 days

Question: can Outrein reliably configure and operate the user's actual inference servers?

Reuse backend adapters, model settings, probes and loading hints. Exercise OMLX directly: model listing, streamed text, native tools, partial tool arguments, cancellation, errors, context limits, vision where supported, usage accounting and unsupported optional fields. Separate advertised support from successfully tested support. Test embedding availability separately; do not make an OMLX-only workflow silently require Ollama.

Deliver: backend contract fixtures and a concise readiness view that explains what this model/server can do and what needs configuration.

Exit: each supported contract passes live testing; unsupported capabilities degrade explicitly without looping or inventing usage. Server restart and interrupted streams leave a recoverable task state.

### 3. Reliable issue-to-patch execution — 3–5 days

Question: can an affordable local model finish a realistic repository change without repeated user rescue?

Reuse goals, worktrees, context budgets, routing, changesets and verification. Start with observed failures, then test selective tool exposure, targeted context and bounded escalation one at a time. Preserve a compact task state: objective, constraints, evidence, completed work and next action. Audit test integrity: a check that the agent weakened must not prove success.

Demo: reproduce a bug, change the code, run independent checks, deliver a reviewable patch, and resume after interruption.

Proposed exit: at least 8 of 10 held-out scoped issues completed across three trials per issue on a declared target setup, zero false success or lost changes, and an explanation for every incomplete run. Report the distribution and human interventions, not just the average. Calibrate the threshold after spike 1.

### 4. Source-grounded knowledge work — 3–5 days

Question: can Outrein produce a useful brief whose material claims are traceable and current?

Reuse PDF/text ingestion, wiki, source storage, project brief and search. Test a mixed folder containing duplicate documents, contradictory revisions, tables and an unanswerable question. Prototype stable source/page references, freshness metadata and explicit separation of source facts from inferred summaries. Evaluate retrieval quality before adding a new vector store.

Demo: generate a Markdown decision brief with citations and a small computed data table; change a source and identify which conclusions need updating.

Proposed exit: every material claim resolves to supporting evidence or is clearly marked as inference/unknown; deterministic calculations match fixtures; no stale source silently supersedes a newer version. Use human assessment for usefulness and semantic support alongside automated citation checks.

### 5. Durable work and a coherent review experience — 3–4 days

Question: do goals, threads, sleep work and ordinary chat share an understandable lifecycle?

Audit existing states before adding an abstraction. Prototype a common presentation of planned, running, waiting, blocked, ready for review, completed and stopped. Keep output, changes, checks, source evidence and next decisions together. Test restart, sleep/wake, cancellation during tools, conflicts and duplicate retries.

Demo: interrupt a task, relaunch Outrein, resume safely, and review one coherent result.

Exit: no lost artifact or repeated external action in the fault fixtures; pending approvals and failed checks remain visible. A persisted transcript alone does not qualify as resumable execution.

### 6. One useful recurring assistant — 3–5 days, after 4 and 5

Question: does proactive work save attention rather than generate noise?

First audit sleep synthesis, project threads and the bots design note to distinguish existing execution from proposed architecture. Prototype one local-folder briefing: detect meaningful changes, summarize only new material with citations, and put proposed actions in an inbox. No external send is required for this experiment.

Exit: repeated runs do not create duplicate proposals, missed schedules after sleep have explicit behavior, and users can see why a notification occurred and stop it. Pilot for a week and record accepted/useful/ignored proposals before expanding connectors.

## Architecture and test map

```text
User objective + project sources
           |
           v
Backend readiness + task capability selection [contract tests]
           |
           v
Existing shared agent runtime + scoped tools [integration tests]
           |
           +--> edits in worktree --> independent checks [held-out tasks]
           |
           +--> source retrieval --> cited artifact [grounding fixtures]
           |
           v
Persisted task state + review evidence [restart/cancel/conflict tests]
           |
           v
User accepts result --> project knowledge [freshness/undo tests]
```

Coverage above is proposed, not a claim that tests exist today. Test gaps to audit: live OMLX contracts; full-feature harness evaluation; independent success validation; citation freshness; restart/idempotency. Clear failure presentation is part of every acceptance test. Backend outage, stale documents, check tampering, interrupted writes and duplicate scheduled runs must each produce an explicit state, not a silent success. Whether current error handling covers these cases remains unverified.

## Product and performance decisions

Make project work the front door, and keep exploration/benchmarking available as the explanation and tuning layer. Preserve Outrein's artistic language: use restrained motion to communicate running/waiting states, legible evidence, and beautiful durable artifacts. Success means a user understands the result and trusts how it was produced.

Measure complete task latency before optimizing token speed. Track model swaps, cold starts, repeated prompt tokens, retrieval latency, peak memory and wasted retries. Test a small and a larger model on the same machine; a faster token stream can still yield a much slower completed task.

## NOT in scope

- A UI redesign: no live visual assessment was conducted, and the user's priority is capability.
- A new agent framework, knowledge store or scheduler before auditing the existing ones: avoid parallel infrastructure.
- Broad connector rollout or unrestricted autonomous desktop operation: first prove one useful workflow and reliable recovery.
- A general plugin marketplace expansion: breadth alone does not establish task success.
- More model dashboards as the main product investment: reuse current diagnostics to improve outcomes.
- New self-modification scope before a broader held-out evaluation: protect against tuning to narrow benchmarks.

## Decisions for the next review

Recommendation: fund spikes 1 and 2 first, then pair developer spike 3 with knowledge spike 4; use their findings to scope 5 and 6. No implementation or TODO backlog changes have been made.

Open decisions: target Mac memory tier; exact OMLX setup; first developer repository/workflow; first knowledge-worker corpus; acceptable task wait time. Full architecture/code-quality/test/performance review is still pending. The current assessment establishes evidence and a proposed sequence, not a completed engineering audit.
