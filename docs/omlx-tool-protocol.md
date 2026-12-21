# OMLX native tool protocol repair

Protocol handling is stricter and the new regression tests pass, but **Qwen3-Coder remains unqualified: 0/8 eligible attempts**, unchanged from the previous baseline. One correct Click artifact was produced without a completed, verified run; it remains a qualification failure.

## Root causes and implementation

Raw generation and chat SSE probes reproduced two distinct failures with Qwen3-Coder-30B-A3B-Instruct-4bit on OMLX 0.6.3rc2:

1. The model can generate a function/parameter envelope without the opening `<tool_call>` marker. In one probe, the raw completion and chat text were identical. OMLX returned the fragment as assistant content, with a normal stop reason and no executable tool call. Outrein previously accepted it as an answer.
2. The model can generate malformed parameter syntax, including `<name=path</name>` and `<parameter=path</parameter>`, without a path value. The installed native parser raises an error; OMLX's fallback can still emit `read_file` with `{}`. Outrein previously dispatched that call, producing a missing-argument tool error.

This is not evidence that Outrein's SSE transport removed valid tool markers. Direct completion probes bypassed the chat tool parser, and invoking the installed parser reproduced the conversion. These diagnostic replays used a 512-token ceiling; they are separate from scored qualification.

The fix reuses the existing OpenAI-compatible adapter, schema checker, recovery loop, and completion tracker:

- Add explicit native format guidance only for Qwen3-Coder on OMLX when native tools are offered. Include the guidance in context/output-budget accounting.
- Validate assembled arguments against required fields and declared types. Reject a malformed batch before dispatching any of its calls. Preserve valid no-argument tools.
- Detect standalone, unfenced native function markup for an offered tool in assistant content. Reject it as a protocol failure; never reconstruct arguments or execute XML extracted from text. Fenced examples and inline quotations remain ordinary content.
- Keep rejected text in diagnostic traces, replace it with a neutral conversation marker, and request one corrected call within the existing run budget. Protocol and output-limit recovery share one retry allowance.
- Mark exhausted protocol recovery as **incomplete**, keep verification **not run**, and preserve cancellation and output-exhaustion precedence. A successful repair still has to pass the original acceptance check.

Generic OpenAI-compatible backends, other OMLX models, and requests without native tools retain their existing behavior. This is a targeted compatibility guard, not a replacement for full JSON Schema validation or a guarantee of task correctness. No UI changes were needed.

## Regression tests

- Rust library: **887 passed, 0 failed, 6 ignored**.
- HTTP contracts through the native CLI: **53/56 passed**. All six new protocol cases passed: markup recovery, empty-argument mixed-batch rejection and recovery, exhausted retry, original step-budget enforcement, shared output/protocol retry allowance, and cancellation.
- Adapter tests cover fragmented transport, required arguments/types, valid no-argument tools, quoted/fenced examples, whole-batch rejection, retained usage, model/backend scope, and output-cap precedence.
- Three pre-existing contract failures remain unchanged: `openai-model-modalities`, `openai-separate-reasoning`, and `ollama-separate-reasoning`. Their assertions were not relaxed.

## Qualification method

The candidate binary was frozen at SHA-256 `cffa22aa56156fd7429ba8ec49d7f6dd747ecad831ebaa071e3ee016eb77a03a` before running the same five task families twice. The 483 fixture files, shared evaluator, validator, model, sampling settings, 32,768-token context, 8,192-token output ceiling, time/step budgets, and acceptance retry limits are unchanged. The only backend configuration difference is a transparent localhost proxy capturing request bodies and raw SSE for diagnosis; it forwards upstream authorization without recording headers or credentials.

These tasks are now regression cases, not fresh holdouts. The two async singleflight attempts remain quarantined from semantic qualification because of the previously documented ambiguous timing requirement. Report raw results across ten runs and eligible results across eight; the previous baseline was 0/10 raw, 0/8 eligible, and 0/6 on the larger Click repository.

## Qualification results

| Measure | Previous baseline | This candidate |
| --- | ---: | ---: |
| Raw qualified attempts | 0/10 | 0/10 |
| Eligible qualified attempts | 0/8 | 0/8 |
| Click qualified attempts | 0/6 | 0/6 |
| Independent artifact passes | 0/10 | 1/10 |
| Execution finished | 6/10 | 2/10 |
| Final public acceptance passed | 3/10 | 2/10 |
| Empty-argument calls dispatched | 7 | 0 |
| Capped agent generations | 6 | 6 |

Both current public-check passes belong to the quarantined async task. Eligible public-check success fell from 2/8 to 0/8. This is not a task-capability improvement: dependency planning regressed from public-test passes with a private duplicate-prerequisite failure to basic ordering/cycle failures. Format guidance and boundary validation were tested together, so this run cannot isolate the guidance's effect on model behavior.

All ten attempts failed the full qualification gate:

| Task | Repeat | Execution | Final public check | Artifact | Main outcome |
| --- | ---: | --- | --- | --- | --- |
| Async singleflight | 1 | Finished | Passed | Fail | Quarantined timing ambiguity |
| Async singleflight | 2 | Finished | Passed | Fail | Quarantined timing ambiguity |
| Dependency planning | 1 | Incomplete | Not run | Fail | Step limit; wrong ordering |
| Dependency planning | 2 | Incomplete | Not run | Fail | Repetition stop; false cycle |
| Click path regression | 1 | Incomplete | Not run | **Pass** | Repetition stop before verified completion |
| Click path regression | 2 | Incomplete | Not run | Fail | Protocol rejection after output recovery was spent |
| Click choice extension | 1 | Cancelled | Not run | Fail | 600-second deadline; earlier public check failed |
| Click choice extension | 2 | Cancelled | Not run | Fail | 600-second deadline; upstream introspection regression |
| Click source explanation | 1 | Incomplete | Not run | Fail | Two capped generations; no required JSON answer |
| Click source explanation | 2 | Incomplete | Not run | Fail | Protocol recovery succeeded, then step limit |

The first Click path artifact passed the independent checker, but the agent stopped in a loop without its configured verification. It was not promoted to a pass. The choice-extension attempts left upstream regressions in shell completion or parameter introspection. The source-explanation attempts never supplied the required complete JSON answer with citations.

## Raw response → parsing → execution evidence

The proxy captured **234 chat response streams**, including two cancelled streams. OMLX logged 232 completed chat responses and no server errors. The audit found:

- **Zero empty-argument calls**, both on the wire and in executed calls.
- **Two uncapped native fragments** returned as ordinary content with `finish_reason=stop`, both rejected by Outrein as `tool_protocol_error`. Each retained its 49 completion tokens in the native trace. Neither became an executed call or a successful answer.
- The Click path attempt had already used output recovery, so the protocol failure ended it incomplete immediately. The final source-explanation attempt used one protocol repair; the next response contained a valid `search_text` call. The rejected text was absent from all 18 subsequent requests in that run, and the next request contained the neutral discard marker.
- **Six capped agent responses** and **two capped background summaries**. There were three background summaries in total. The six capped tool-enabled fragments were discarded by the existing output guard; three additional markup-containing end-of-run summaries had tools disabled and belonged to incomplete runs. Thus the eleven markup-containing responses were not eleven new protocol failures or successful calls.
- Remaining execution failures included seven actual shell syntax failures, four suppressed repeats, five unmatched edits, one no-op edit, and one invalid search regex. Test-command failures also remain in the trace; these include expected failing tests before repairs and should not all be counted as integration defects.

The new guard was exercised against live OMLX output, and successful protocol recovery was observed. Neither demonstrates successful task completion; the unchanged acceptance gate still rejected every eligible attempt.

## Integrity, timing, and limitations

All **483 fixture files**, the shared evaluator and validator, the frozen binary, and all frozen runtime/runner/UI source hashes remained unchanged during qualification. No calls into private evaluation assets were detected; the configured `verify` hook is the authorized exception. Backend configuration differed only by the capture proxy URL; the three generated summary settings were separated from model/runtime preferences. Credentials were absent from wire and diagnostic captures.

The run took about **54.1 minutes**, with a median attempt of 318 seconds and two 600-second timeouts. These are observations, not a controlled speed comparison. OMLX logged seven prefill-throttling events; maximum reported prompt size was 19,385 tokens. The diagnostic proxy also delayed upstream cancellation into the following attempts by **12.3 and 2.1 seconds**, because it noticed the downstream disconnect when another upstream chunk arrived. Outrein itself returned at its original deadline. Those overlaps confound timing and deadline-sensitive comparisons for the following attempts; they are retained in the evidence rather than hidden or replaced with cleaner reruns.

After inference was idle, 1,890 regenerable SSD-cache entries were cleared. Free disk space rose from 5.8 to 50.1 GiB, and Qwen3-Coder remained loaded. Model weights and task artifacts were retained.

These are two repeats of previously observed tasks, not fresh generalization evidence. The combined guidance/guard intervention needs an ablation before claiming a quality gain. The next focused experiments should separate proactive format guidance from validation/recovery, improve the transition from a correct edit to configured verification, and address generation repetition and capped context summaries under the same acceptance checks.

Implementation changes are confined to `src-tauri/src/openai.rs`, `agent.rs`, `completion.rs`, `error.rs`, and `bench/backend-contracts.py`; the UI and qualification runner were not changed in this intervention. Sanitized machine-readable evidence is in [omlx-tool-protocol-evidence.json](omlx-tool-protocol-evidence.json). Raw prompts, model responses, private oracles, and workspaces remain in the private evaluation bundle.
