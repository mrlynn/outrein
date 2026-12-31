# Harness reliability follow-up

Inspected base: `6e17ceb`. Scope: cancellation, interrupted streams, retry accounting, and subagent recovery. Findings below are code-inspection findings, not live-model performance measurements or independently reproduced races.

## Check repair

The mobile build required restoring the existing npm lockfile dependencies. Feather PNGs had identical decoded pixels but different encoded bytes, including with the pinned Python packages. With the maintainer's explicit exception, `feathers.py --check` now compares RGBA pixels and dimensions against the stored plates. Two generated runs must still have identical file hashes. Stored plates must still match their manifest hashes, and generated/stored filename sets must agree. The existing manifest test remains unchanged. New synthetic tests cover encoding differences, pixel changes, manifest corruption, and nondeterminism.

## Findings and priorities

| Priority | Area | Evidence | Next acceptance test |
| --- | --- | --- | --- |
| High | Cancellation before tool dispatch | `agent.rs::run_one` has no entry cancellation check. Main, planning, and subagent loops check cancellation after tool execution. A stop arriving after streaming but before dispatch can therefore reach a tool. | Stop when the assistant tool-call event arrives; assert no tool starts or changes files. Cover the main and subagent paths. |
| High | Cancellation during approval | `runtime.rs::stop_chat` denies existing pending approvals. `run_one` reads the cancellation flag after approval, but the allow branches do not reject a concurrently stopped run. A newly registered approval after stop may also miss the one-time pending-approval sweep. | Coordinate stop and approval registration/response with barriers; prove no new side effect and no stranded approval. Review this separately because it touches approval handling. |
| Medium | Subagent recovery | `run_subagent` retries unsupported native tools once, but returns immediately on other stream errors or incomplete output. Unlike the parent loop, it has no bounded output/protocol recovery or repeated-tool guard. A no-call empty reply becomes a successful empty report. | Fake-server cases for empty replies, malformed calls, exhausted output, and repeated reads. Recovery must stay within the eight-step cap and never execute calls from rejected output. |
| Medium | Retry accounting | Main output/protocol retries consume steps and share one recovery allowance. `complete_step` may make up to four model attempts within one outer step. Ollama can retry transient HTTP failures three times plus a logprob compatibility retry; a subagent's one native-tool fallback decrements its step count. These paths are bounded, but step counts are not request counts. | Assert exact request counts for combined fallback/routing/recovery sequences. Track attempted requests separately from logical steps before changing retry policy. |
| Medium | Usage on interrupted attempts | Both main and subagent paths return on transport errors before their normal usage-recording blocks. Partial usage supplied before failure can therefore be absent from totals; subagent protocol errors take this path too. | Send usage followed by a stream error; verify recorded known usage, failed attempt status, and zero dispatched calls. Do not invent token counts when the server supplies none. |

## Existing protections

- Ollama requires a `done` chunk; EOF without it returns an error. OpenAI-compatible streaming requires a completion marker and withholds assembled calls on premature EOF.
- Both streaming clients select on cancellation while waiting for network output. Ollama backoff is cancellable.
- Main generation recovery is bounded, discards pending calls, and constrains recovery output. It does not blindly rerun tool side effects.
- Subagents have an eight-step cap and check cancellation between iterations and after tools.

The next implementation should start with deterministic cancellation reproductions, then handle subagent recovery and request/usage accounting in separate small patches. Do not automatically replay interrupted side-effecting calls. No claim of measured speedup or improved end-to-end task success is made by this audit.

## Cancellation reproduction and fix

The follow-up reproduced four failures in the original implementation: a pre-cancelled write executed, queued Approve and AlwaysAllow responses executed after Stop, and a cancelled approval with no response remained blocked. The normal-approval control passed. All five cases passed after the fix.

`run_one` now checks cancellation on entry and immediately before execution. A shared `tool_decision` helper makes all five tool-related approval waits cancellable, gives cancellation priority over queued responses, rechecks cancellation after receiving a response, and removes the pending entry. Additional regressions cover every granting decision variant and cancellation after the approval future has already returned Pending. This addresses the first two findings above for pending work; it does not abort or roll back a tool that has already started executing. Subagent recovery and retry/usage accounting remain follow-up work.

## Subagent recovery follow-up

Five initial fake-server regressions failed before this change: empty replies, malformed batches, output limits, repeated empties, and mixed failures followed by a valid eighth-step report. They pass with recovery enabled. Empty and rejected replies now receive a concise correction in the next system prompt rather than entering conversation history. The whole invalid batch is discarded before execution. Recovery uses the existing 2,048-token output ceiling and consumes the same eight-step allowance as productive steps. Native-tool fallback no longer refunds an attempt. Exhaustion returns an unsuccessful delegation; interrupted transport is still not retried automatically. Additional tests exercise native fallback, JSON and protocol errors, repeated malformed/truncated replies, and normal tool execution after recovery. Transport-level request retries and broader usage accounting remain separate follow-ups.

## Retry and usage accounting follow-up

An additive v58 migration adds nullable physical request counts and logical-step IDs to usage rows. Historical request counts remain unknown. Agent invocations, subagents, compaction, and answer self-checks scope their request counters independently; provider HTTP retry paths increment them when the request future is actually polled. Main tool-mode fallback and routing share a logical-step ID, while new recovery iterations consume new logical steps. Compaction belongs to the step it supports. Project/chat/model totals expose `modelRequests` and `untrackedSteps` alongside logical `steps`; historical exports may lack the new fields. A routed step can appear in each participating model's breakdown, so per-model logical-step counts are not additive.

Usage rows are recorded before stream error handling. OpenAI-compatible usage snapshots are delivered as they arrive, including alongside stream errors; Ollama error chunks expose usage without their pending calls. Cumulative token snapshots replace previous values rather than summing them. Missing token counts remain null rather than being estimated as zero. The totals sum known values only. HTTP requests that never report token usage still count as requests. Process termination or dropping an entire run future before it returns is not made durable by this change.

## Coverage follow-up after fresh-agent review

Four additional regressions exercise the previously unverified combinations. The accounting case drives two large reads, real history summarization, heavy-to-fast reconciliation, and native-tool fallback through `run`. It asserts seven physical requests and their individual known token counts, three logical steps, summary reuse across routing/fallback, and exclusion of the discarded call from history. The summary, reconciled attempt, rejected native request, and successful fallback share one logical-step ID.

Folder and branch cases exercise `run_one`; the app case exercises the real `ask_app` approval entry point without accessing a live Mac app. Each covers cancellation with no response, queued session/persistent or branch/stay decisions, pending-entry cleanup, absence of persisted grants or branch choices and file changes, and a successful approval control. These tests do not claim live accessibility-tool execution coverage.

Mutation checks confirmed that all three approval regressions fail when their entry points bypass the cancellation-aware wait, and that the accounting regression fails when each routed attempt receives a new logical-step ID. The temporary production mutations were restored; this follow-up changes tests and documentation only. Fresh-agent static review still does not replace isolated independent verification.

## Specialized waiter and success-control follow-up

Three further cancellation tests explicitly poll the actual folder, app, and branch approval futures to `Pending`, verify the pending registration, and only then issue Stop. Each covers both an unanswered receiver and queued approval choices before the next poll, without scheduling sleeps. The existing success controls now assert the exact chat-local folder grant (and no global/other-chat grant), the persisted branch choice, the proposed branch being checked out, and preservation of `main` alongside the new branch.

All 13 cancellation tests passed. Mutation checks made the three new tests fail when cancellation wakeup was disabled, and made the success controls fail when folder-grant or branch-choice persistence was omitted. The temporary production mutations were restored. These additions remain shared-workspace regression evidence, not isolated independent verification.

## Stream completion markers and tool dispatch

The next audit found that the OpenAI-compatible client overwrote an explicit `finish_reason: "length"` with a later `stop` or `tool_calls` marker. Without usage at the output cap, a truncated response could therefore dispatch assembled calls. A fake-server agent regression reproduced an actual file write from such a response, and a client regression reproduced the lost output-limit reason.

Explicit output limits now remain authoritative throughout the stream. Existing finalization discards the calls, preserves reported usage, and invokes the existing bounded recovery path. The client regression covers both later markers with missing and below-cap usage. The agent regression checks unchanged files, no dispatched/stored tool calls, no tool messages in recovery context, and exactly one recovery request; a normal-completion control still writes successfully. Both regressions failed before the fix and passed after it. This fixes conflicting completion markers, not transport interruption replay; prematurely ended transports remain errors.

## Stream encoding integrity

The OpenAI-compatible SSE reader decoded complete lines with `String::from_utf8_lossy`. Malformed bytes inside JSON strings became replacement characters, so corrupted reply text and tool arguments could become valid data and reach the caller. Ollama already parses its JSON directly from bytes and rejects invalid string encoding.

The SSE reader now validates UTF-8 after buffering a complete line and returns a stream error on invalid encoding. It does not retry or emit its assembled pending calls. A raw-byte server regression failed before this change and passed afterward: invalid leading bytes, truncated multibyte sequences, and invalid continuation sequences are rejected in both text and tool arguments, including when an earlier valid call is already buffered. Earlier known usage remains available, and no successful completion is emitted. A control preserves accented text, Japanese text, an emoji, and a literal valid replacement character exactly. All 24 OpenAI-client tests passed after the change. This is encoding validation, not schema validation or automatic transport replay.

## EOF finalization follow-up

A completed `finish_reason` previously allowed transport EOF to finalize pending calls while silently discarding an unterminated trailing line. Client and agent regressions reproduced the failure; the agent wrote a file from the affected response.

At transport EOF, the OpenAI-compatible reader now rejects a non-whitespace remainder before tool finalization. It retains the existing behavior for clean EOF after an explicit finish reason and for whitespace-only tails. An explicitly terminated `[DONE]` still ends the stream. Tests cover an unterminated error object, partial JSON, an unterminated sentinel, and malformed bytes after a valid finish reason. Controls cover clean EOF, whitespace, a complete usage line, and a terminated sentinel. The agent regression verifies no file write, no stored/dispatched calls, exactly one physical request (no automatic retry), and preservation of already-reported usage. Both failure regressions passed after the fix. This does not add general SSE multiline-data or CR-only framing support.

## Response-choice isolation

The stream parser did not retain response-choice indices and combined every choice's text, reasoning, calls, and finish markers. Three regressions reproduced mixed text, an alternate choice finalizing an interrupted primary response, and an actual file write from an alternate choice while the selected response requested no change.

The client now processes only choice zero before any choice-specific side effects. Missing/null indices retain the existing choice-zero interpretation for compatible servers. Response-level usage is still preserved. Regressions verify fragmented selected-call assembly despite colliding alternate tool indices, selected text/reasoning/finish status, retained usage, incomplete-primary rejection, unchanged files, a saved selected answer, and no extra agent requests. All three regressions failed before the fix and passed afterward. This is single-completion selection, not support for presenting multiple alternatives.

## Combined interruption and user-retry scenario

A combined regression now exercises both OpenAI-compatible and Ollama responses through `run`, followed by the UI's `branch_at`/resend path. The failed response includes an assembled append command and no terminal completion; the OpenAI response additionally includes a partial second tool call. Both report cumulative usage before EOF. The successful user retry uses a non-idempotent shell append, then a final answer.

Both scenarios pass without a production change. Assertions require zero writes and one request before the explicit retry, exactly one appended line afterward, no abandoned file/text/calls in the retried context, one matched successful tool-call/result pair, the original failed turn retained as an archived version, and cleanup of running/pending state. Usage retains three physical requests and three distinct logical steps, with per-attempt counts `(17,3)`, `(23,4)`, and `(29,2)`; earlier cumulative snapshots are not added twice. The fixture exercises premature EOF, not an arbitrary process crash or replay after a tool has already started. No general exactly-once guarantee is claimed.
