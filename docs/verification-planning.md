# Generation loops and verification planning

## Why the correct Click repair stayed unverified

In the preceding qualification, the first Click Path attempt made the correct `return self.coerce_path_result(rv)` repair and passed targeted tests. Independent post-run evaluation passed 628 tests plus the separate Path checks. The agent nevertheless kept running overlapping test subsets, survived a history compaction, and stopped at the repetition guard after 29 model steps. It never produced the final answer that triggers the configured acceptance command.

The agent loop invoked automatic verification only after a final answer. Its hard-stop path exited before that verifier. Instructions also inaccurately suggested that verification ran immediately after modifications. Passing selected tests was therefore neither sufficient to finish the run nor evidence of configured verification.

## Changes

- Keep verification-planning state outside model history. After an edit, two successful shell calls or repeated successful work can trigger a final-answer handoff. These signals schedule verification; they never establish correctness.
- Reserve the last two normal model steps for that handoff when a configured check is available. It consumes the existing step budget and temporarily disables tools. An actual final answer must precede the existing review and acceptance flow.
- Reject empty answers, attempted calls, and unfenced native tool markup during the handoff. Cancellation, staged-edit review, failure retries, and completion gates retain their existing semantics.
- Reset handoff readiness after a failed check, reopening normal work within the original step and retry limits.
- Cap the existing single generation-recovery response at 2,048 tokens, or the lower user limit. Restore the normal output ceiling afterward. This bounds recovery cost; it cannot detect repetition hidden inside OMLX’s buffered native tool envelopes.

## Regression validation

Rust: **890 passed, 0 failed, 6 ignored**. CLI contracts: **69/72 passed**. All 16 new cases passed; the three failures are the same pre-existing `openai-model-modalities`, `openai-separate-reasoning`, and `ollama-separate-reasoning` cases.

Coverage includes the successful-subset loop, rejecting a bad result despite successful subset commands, bounded repairs, answer-dependent acceptance, no-check behavior, ignored handoff calls and markup, empty answers, cancellation, staged-edit rejection, hard step limits, truncation, and transient OpenAI/Ollama recovery budgets. The recovery budget sequence is tested as 8,192 → 2,048 → 8,192, with a lower 512-token user ceiling preserved throughout.

## Qualification method

The frozen candidate runs Qwen3-Coder-30B-A3B-Instruct-4bit on OMLX directly, using the same ten attempts, 483 fixture files, evaluator, private validator, context and configured output limits, deadlines, step limits, and acceptance commands as the previous qualification. The singleflight task remains quarantined. These are regression tasks, not fresh holdouts. The direct endpoint removes the preceding diagnostic proxy’s cancellation delay; timing comparisons are descriptive rather than controlled.

## Qualification result

**0/8 eligible attempts qualified, unchanged from the preceding 0/8.** Raw score: 0/10. Click: 0/6. All ten runs ended incomplete, and none reached the configured public acceptance command. One artifact passed the independent evaluator. These results do not demonstrate a live capability improvement.

| Task | Attempt | Artifact passed | Runtime / verification | Steps | Seconds | Stop |
| --- | ---: | :---: | --- | ---: | ---: | --- |

| a-singleflight | 1 | No | incomplete / notRun | 11 | 50.6 | Invalid final-answer handoff |
| a-singleflight | 2 | No | incomplete / notRun | 11 | 43 | Invalid final-answer handoff |
| b-dependency-plan | 1 | No | incomplete / notRun | 27 | 226 | Invalid final-answer handoff |
| b-dependency-plan | 2 | No | incomplete / notRun | 14 | 91.4 | Invalid final-answer handoff |
| c-click-path | 1 | No | incomplete / notRun | 11 | 52.3 | Native-call fragment after shared recovery |
| c-click-path | 2 | Yes | incomplete / notRun | 17 | 109.8 | Invalid final-answer handoff |
| d-click-choice | 1 | No | incomplete / notRun | 16 | 588 | Output cap after recovery |
| d-click-choice | 2 | No | incomplete / notRun | 13 | 323.1 | Native-call fragment after shared recovery |
| e-click-config | 1 | No | incomplete / notRun | 15 | 536.6 | Output cap after recovery |
| e-click-config | 2 | No | incomplete / notRun | 23 | 573.2 | Output cap after recovery |

## Observed limitation during qualification

The second Click Path attempt again produced a correct artifact: independent evaluation passed 628 tests, with 22 skipped and one expected failure, plus the independent Path checks. The runtime reached its handoff at step 17, but the model attempted another tool call instead of supplying a final answer. The run correctly remained incomplete and unverified. Its persisted request includes the handoff instruction and an empty tool list. OMLX reported `stop` while the content still contained native tool-call markup; the handoff validator rejected it. Earlier scheduling alone therefore does not establish reliable final-answer compliance with this model.

This is a conservative scheduling heuristic, not a proof that the workspace is ready. Two successful shell commands can be exploratory diagnostics. A failed configured check still reopens work within existing limits, but a refused handoff stops incomplete. The live refusal cases show that the heuristic needs further evaluation before claiming a capability gain.


## Evidence audit

- Five handoffs reached the no-tools final-answer step. All five requests contained the handoff instruction and no offered tools; all five responses were reported as `stop` by OMLX but contained native-call markup and were rejected. No pending call was dispatched by the handoff.
- Seven ordinary 8,192-token responses ended at the output cap. Four output-limit recoveries and one protocol recovery used a 2,048-token ceiling. Native trace requests and server logs agree on 153 requests at 8,192 and five at 2,048. Subsequent normal steps restored the configured ceiling. There were no additional background-summary requests in this run.
- Three attempts ultimately stopped at a repeated output cap; two stopped on native-call fragments after the shared recovery allowance. No empty-argument tool calls reached execution.
- Seven actual shell syntax failures, four unmatched edits, fifteen other failed shell calls, and one failed read remain. These include expected diagnostic/test failures; they are not all integration defects. There were no observed calls into private evaluation assets.
- OMLX recorded 158 completions, six prefill-throttling events, nine unclosed-envelope warnings, zero server errors, and a maximum prompt of 16,250 tokens. Run durations sum to 2,594 seconds (43.2 minutes), with a 167.9-second median. This is not a controlled speed comparison with the earlier proxy-instrumented run.
- All 646 frozen source files, the binary, 483 fixture files, evaluator, and validator remained unchanged through qualification. The existing private validator and reference self-tests were preserved, not rerun or revised. The candidate changed only the planned runtime behavior; no acceptance checks were weakened.
- After inference became idle, 1,230 regenerable SSD cache entries were cleared. Qwen3-Coder remained loaded; model weights, workspaces, and evaluation artifacts were retained. Free disk increased from 16.4 to 23.9 GiB at the cleanup measurement.

## Next focused experiment

The unresolved boundary is finalization with an existing native-tool conversation. Test a bounded, explicit finalization exchange that preserves the actual answer and source evidence while preventing another tool envelope. A changed prompt or request policy must be evaluated as a new frozen candidate. Do not synthesize a successful answer, treat `finish_reason=stop` as proof of completion, or promote post-run artifact checks into runtime verification. Separately, investigate generation-loop detection at the OMLX serving boundary, where buffered envelope content is visible.

The new handoff should be treated as unqualified for Qwen3-Coder, despite passing deterministic regression tests. Its two-successful-shell heuristic can interrupt exploratory work; that tradeoff needs explicit comparison in the next candidate.

## Reproduction and evidence

Machine-readable evidence: [verification-planning-evidence.json](verification-planning-evidence.json). Scope and regression design: [verification-planning-plan.md](verification-planning-plan.md). Previous comparison: [omlx-tool-protocol.md](omlx-tool-protocol.md).

Private evidence is retained at `/Users/michael.lynn/.codex/evals/outrein/2026-12-21-verification-planning`: `qualify.py`, `manifest.json`, `runtime-freeze.json`, `outrein-frozen`, `results/`, `data/outrein.db`, regression logs, `trace-analysis.json`, `handoff-evidence.json`, `server-evidence.json`, `failure-audit.json`, and `integrity.json`. The DB contains backend credentials and is not a public artifact. The runner records all ten attempts and asserts fixture/source integrity; reruns require a separate evidence directory.

Runtime changes are in `src-tauri/src/agent.rs`, `verify.rs`, `completion.rs`, `openai.rs`, and `steplimit.rs`; CLI regression cases are in `bench/backend-contracts.py`. The refined UI was not changed by this work.
