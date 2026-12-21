# Reliable finalization after tool use

## What already exists

Reuse `verify::Handoff`, its scheduling state, the real final-answer requirement, native-fragment validation, the completion tracker, review/apply flow, caller-owned acceptance commands, answer files, and bounded check retries. Keep ordinary working history in the database. The adapter already maps native calls and preserves output-limit failures.

## Scope challenge and implementation direction

The installed Qwen3-Coder Jinja template renders historical `assistant.tool_calls` as native XML and `tool` messages as tool-response blocks even when no tools are offered. The old handoff only removed definitions and appended an early system instruction; its last message remained a tool result. OMLX also merges server-side MCP tools unless `tool_choice` is explicitly `none`. Neither an omitted tools field nor `finish_reason=stop` proves a final answer.

Compare the saved failing Click request with explicit tool disablement, a recent final-answer instruction, and a textual evidence projection. Choose the smallest successful request change. A handoff projection, if needed, must preserve user instructions, actual call arguments and outputs, citations, images, and failed results without asserting success. It must be ephemeral: a failed acceptance check reopens the original native conversation and the existing bounded repair flow.

Keep this within the existing agent, verify module, OpenAI adapter, and CLI contracts. No service or dependency is needed. No repository TODOS.md or CLAUDE.md exists. The user has already selected the implementation and unchanged qualification scope; routine fixes use the engineering-review skill's obvious-fix escape hatch.

## Data flow and tests

```text
ordinary native tool history (unchanged in DB)
  -> verification handoff selected
  -> fitted evidence + recent final-answer instruction, no offered tools
  -> OMLX tool_choice=none (no server-added tools)
  -> real model response
      valid final answer -> existing review and actual configured check
          pass -> verified completion
          fail -> original native history, bounded repair
      native markup / pending call / empty -> incomplete, no check
      truncation / cancellation -> existing recovery and completion gates
```

Regression coverage must assert exact argument/output preservation, no structured tool-history blocks at a projected handoff, final instruction surviving context fitting, native history restored after check failure, explicit OMLX tool disablement, unchanged ordinary tool calls, failed-check and review rejection, cancellation, output caps, and refusal to execute call markup. Use real CLI HTTP contracts plus Rust unit tests. Re-run the same ten qualification attempts, with all 483 fixtures, evaluator and validator hashes, model settings, original step/time/retry limits, and quarantine unchanged. Freeze the runtime before scoring. Saved-request replays are diagnostics, not qualification passes.

## Failure modes

- Model still emits a call: retain rejection and zero side effects; test it.
- Evidence grows past context: fit before appending the final instruction and account for its tokens; test preservation under pressure.
- Check fails: restore native tools and history without persisting synthetic instructions; test it.
- Server adds tools despite absent definitions: explicitly send `tool_choice=none` for no-tool OMLX requests; test both sides of the branch.
- Timeout or partial output: preserve cancellation and output-limit gates; existing and new contracts must pass.

## NOT in scope

- Accepting post-run artifact checks as runtime verification: violates the completion contract.
- Inventing a final answer or parsing markup into executable calls: would hide the failure.
- Changing task criteria, fixtures, private oracles, step limits, output defaults, deadlines, or retry allowances: invalidates comparison.
- Editing OMLX or the model template, changing models, redesigning UI, or adding new serving features: unnecessary for this request-boundary fix.

No new TODO process or unresolved product decision is needed for this bounded experiment. Buffered generation-loop prevention remains a separately documented serving limitation.
