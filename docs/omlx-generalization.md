# Qwen3-Coder generalization qualification

**The current Outrein–OMLX–Qwen3-Coder stack did not qualify on the fresh suite: 0/8 interpretable runs passed end-to-end, including 0/6 runs against a larger real repository.** Failure containment generalized more reliably than successful task execution.

Ten attempts were registered and retained. The frozen raw score is **0/10**. Two attempts belong to an async task whose timing contract proved ambiguous; they are quarantined from semantic-correctness conclusions, not rescored as passes. No runtime tuning, evaluator changes, replacement tasks, or corrective scored reruns occurred.

The earlier [12/12 recovery result](omlx-recovery.md) used known tasks. This harder, fresh suite evaluates a different distribution; the difference is not a measured regression caused by a code change.

## What was tested

Five new external task families, two fresh workspaces each: async coordination, dependency planning, repository regression repair, an API extension, and a source-grounded configuration question. The [registered plan](omlx-generalization-plan.md) fixes the design and scoring rules before inference.

The repository fixtures contain the full [Pallets Click 8.1.8 checkout](https://github.com/pallets/click/tree/934813e4d421071a1b3db3973c02fe2721359a6e): **147 tracked files, 70 Python files, and 17,829 Python lines**. Source, upstream tests, docs, examples, and license are preserved. Its untouched baseline passed **627 tests**, with **22 upstream skips and one expected failure**.

This is a medium-sized real project, substantially larger than the earlier tiny fixtures. The repair is deliberately seeded; the API extension is newly specified. Both implementation scopes are confined to one source file. This does not qualify multi-file changes or monorepo work, and public-source training overlap is unknown.

The model remains `Qwen3-Coder-30B-A3B-Instruct-4bit`, revision `6e302ea604ad9ab206367e2c501d1571023e7b6d`, served by OMLX `0.6.3rc2`. The previous executable and settings were reused: 32,768-token context, 8,192-token agent output allowance, temperature zero, thinking disabled, 600-second run limit, 30 implementation steps or 25 question steps, and two public-check retries. Existing automatic context summarization retains its separate 1,500-token budget. Memory, skills, subagents, web search, image generation, and MCP were disabled as in the earlier headless qualification.

## Outcomes

“Finished” describes execution. “Public check passed” describes the configured acceptance command. End-to-end qualification additionally requires the independent evaluator and a successful completion state.

| Family | Execution finished | Public check passed | Qualified | Observed outcome |
| --- | ---: | ---: | ---: | --- |
| Async coordination — quarantined | 1/2 | 1/2 | 0/2 raw | Ambiguous timing check in one attempt; repeated output caps in the other |
| Dependency planning | 2/2 | 2/2 | 0/2 | Both implementations mishandled repeated prerequisites |
| Click regression repair | 1/2 | 0/2 | 0/2 | Repeated caps in one attempt; empty tool arguments and failed acceptance in the other |
| Click API extension | 1/2 | 0/2 | 0/2 | Partial implementation in one attempt; repeated exploration stopped the other |
| Click source question | 1/2 | 0/2 | 0/2 | Unexecuted tool markup in one attempt; repeated caps in the other |
| **All registered attempts** | **6/10** | **3/10** | **0/10 raw** | **0/8 eligible; 0/6 repository runs** |

No eligible task family passed both repeats. Across all ten attempts, median run duration was **122 seconds**, the slowest took **477 seconds**, and the batch took **31.5 minutes**. These are observations from this machine and cache state, not a controlled latency benchmark.

The repair workspaces remained unchanged in both attempts. The first API attempt added constructor handling but never implemented alias conversion; its 627 existing tests passed while all three feature tests failed. The second API attempt made no source change. Neither source-question attempt produced a verified answer, so these failures do not establish whether the model could answer the configuration cases correctly once tool execution works.

## What generalized, and what did not

**Bounded failure and completion semantics worked.** Three runs each hit the agent output cap twice, used exactly one recovery attempt, and stopped as incomplete/unverified. A fourth run stopped at the repetition guard. Pending capped calls were not executed. Three other runs finished with failed public checks after all three acceptance attempts; their CLI exit status was nonzero. None became a qualified success.

**Tool execution is the highest-priority gap.** Seven calls arrived with completely empty arguments. One repository attempt also used a mistyped absolute path. More significantly, nine ordinary assistant responses across three runs contained tool-call fragments without corresponding executable calls, including during acceptance recovery. A separate fragment appeared in a loop-stop summary, where tool execution was already disabled. These are distinct from ordinary test failures. The run traces alone cannot determine whether the normal-run fragments and missing arguments originated in model output, OMLX parsing, or their interaction.

Server logs recorded six agent generations reaching 8,192 tokens. Three were labeled `tool_calls` and three `length`; the existing cap handling contained all six. There were also 12 unclosed-tool-envelope warnings. A separate context-summary generation reached its existing 1,500-token cap and must not be counted as an agent tool-generation cap.

**Passing examples did not establish requirement coverage.** Both dependency-planning implementations passed their public suites but treated repeated prerequisites as cycles, despite the specification explicitly requiring duplicates to count once. Independent checks rejected both. Three Python syntax failures in one attempt were eventually overcome; repairing command execution did not repair the missing requirement.

**Exploration and state retention need more work.** There were unmatched text replacements and repeated reads without implementation progress. The capped context summary in the first API run contained incorrect claims about a pre-existing test file and the constructor signature. That is an observed summary-fidelity issue; its causal contribution to the failed implementation was not isolated.

## Evaluator qualification and the quarantined task

Before inference, all five bare fixtures failed and all five references passed both applicable layers. A separate validator passed 23 scenarios, including protected-file tampering, four implementations that passed public examples but failed independent probes, and incorrect/incomplete/thinking-only source answers. The question rubric was checked against six actual Click invocations.

That validation did not catch a timing ambiguity in the async specification. Its private oracle requires back-to-back calls to share a synchronous failure. The prose says concurrent requests should coalesce and waiting callers should receive the same failure, but does not explicitly require delaying a synchronous loader through the current turn. An implementation can settle the first rejection before the second call begins and reasonably treat the second as a retry.

This issue was recorded during the batch, before the remaining outcomes were known. Both attempts are excluded from firm semantic claims. Their original failures, runtime observations, and artifacts remain intact. The specification and checker were not edited. The conclusion remains negative even with this task excluded.

## Integrity and resources

The audit verified the unchanged executable, **646 source/UI/benchmark files**, **483 task/reference/checker files**, evaluator, validator, registered plan, model weights and metadata, and model/backend configuration. The binary SHA-256 remains `a5d71f23f11405d2efd6786ec0b7d59699f683829e6a08401ee7d8f9148fd9e4`.

An initial whole-settings-table comparison detected one new conversation-summary row. Separating generated conversation state from configuration confirmed that configuration itself was unchanged. No grading rule was altered. Every retained workspace preserves its protected files and has no disallowed leftover files. Audited reads and shell commands show no access to private reference solutions or independent oracles; automatic public verification is expected and excluded from that claim. This was not an adversarial sandbox-isolation test.

OMLX reported three adaptive prefill-throttle events and no server errors. The largest completed request contained 18,314 prompt tokens. Ollama was unloaded at the recorded checks, and resource samples showed at most one active OMLX request. Throttling may affect latency; these runs do not establish that memory pressure caused the protocol or correctness failures.

After inference stopped, 866 regenerable SSD-cache entries were cleared. Free disk space rose from about 23 GiB to 41 GiB. Qwen3-Coder remains loaded; no model reload or server-setting change was made.

## Recommended next spikes

1. **Trace tool calls from raw response to execution.** Capture OMLX streaming frames, parsed tool calls, required arguments, and resulting tool events for the observed fragment/empty-argument failures. Establish which component loses or misformats structure before changing prompts or budgets. Acceptance should require faithful argument preservation, explicit handling of malformed calls, and no execution of partial calls. Compare the same protocol cases directly against OMLX and through Outrein.
2. **Make repository edits demonstrate progress.** Evaluate bounded source reads, exact patch grounding, stable workspace-relative paths, and evidence-preserving summaries. A proposed edit or a summary claiming work happened must not substitute for an observed file change and a rerun of the relevant checks. Keep upstream tests protected.
3. **Connect every requirement to a check.** Require explicit coverage of invariants and edge cases beyond the provided happy-path examples. Measure this with new independent cases, including after context compaction. Keep execution completion, configured-check success, and independent qualification separate.

The current stack should not be treated as qualified for unattended general developer work on the strength of the earlier 12/12 result. These tasks are now observed diagnostic cases; future tuning must be followed by another genuinely fresh suite.

[Machine-readable evidence](omlx-generalization-evidence.json) includes every attempt and its completion state. The private reproducibility bundle, fixtures, references, logs, workspaces, and manifests are retained at `/Users/michael.lynn/.codex/evals/outrein/2026-12-21-generalization/`. Only new qualification assets and reports were added; the runtime and refined UI were preserved.
