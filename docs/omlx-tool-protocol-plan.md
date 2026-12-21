# OMLX tool protocol repair plan

## Scope review

Reuse the OpenAI-compatible adapter's SSE assembly and exact tool-name mapping, the existing schema checker in failures.rs, and the agent's bounded recovery and completion tracker. The current failure is reproducible before execution: raw Qwen3-Coder generation can omit the outer opening marker, or emit malformed parameter tags; OMLX's fallback can turn the latter into a named call with empty arguments. Outrein currently accepts either as an answer or dispatchable call.

The minimum change is protocol guidance for this model/backend combination, validation at the native-call boundary, and typed incomplete/recovery handling. Keep UI, model weights, sampling/output/context limits, acceptance commands, fixtures, and private oracles unchanged. No permissive parsing or execution of XML fragments from prose. Invalid batches execute no calls. No-argument tools remain valid when their advertised schemas permit them.

## Test flow

```text
Raw generation -> OMLX parser -> SSE -> Outrein assembly
                                       |
             +-------------------------+----------------------+
             |                         |                      |
        valid offered calls      schema/markup error      cap / EOF
             |                         |                      |
       existing permissions      typed protocol failure   existing guard
             |                         |
          execute             discard response from context
                                       |
                            one repair within original limits
                                       |
                          valid next call / incomplete stop
```

Regression coverage: fragmented SSE, missing/incorrect argument types, valid empty schemas, malformed XML as prose, quoted/fenced examples, mixed valid/invalid batches, cancellation and truncation precedence, successful repair, exhausted repair, no side effects from rejected calls, and honest completion states. Preserve all existing native/prompt tool behavior outside the scoped compatibility path.

Live probes retain raw completion text, chat SSE, the installed OMLX parser result, and native execution traces. Freeze the candidate after tests, then rerun the same ten qualification attempts with original evaluator hashes, budgets, and two repeats. These are now regression tasks, not fresh holdouts. The async task stays quarantined; report raw 10-run and eligible 8-run results separately, alongside the preceding 0/10 raw and 0/8 eligible baseline.

## NOT in scope

- Relaxing or rewriting task acceptance: would invalidate comparison.
- Repairing or executing incomplete XML heuristically: arguments may be missing or ambiguous.
- Larger output budgets, more acceptance retries, model replacement, or server upgrade: not needed to isolate this fix.
- Repository editing strategy and summary fidelity improvements: retain as separate follow-up findings rather than mixing interventions.

No repository TODOS.md or CLAUDE.md was found. No new external service is needed. Raw traces remain in the private evaluation bundle; credentials are never written to those captures.
