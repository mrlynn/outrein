# Generation and shell recovery

**Qwen3-Coder passed all 12 regression runs**, up from 9/12 in the preceding
integration screen: 6/6 visible and 6/6 reused held-out. Acceptance and independent
oracle checks were unchanged. The UI and model settings are unchanged.

This improves recovery around failures; it does not make the model incapable of
looping or emitting bad shell syntax. One natural generation exhaustion and nine
shell syntax failures still occurred, and the affected runs finished with passing
checks. The prior malformed-name fix also held: no `ggrep` / `gglob` errors recurred.

## Root causes and changes

1. **Generation:** Qwen3-Coder sometimes repeats tool markup until its output cap,
   leaving an unclosed envelope. The preceding integration correctly withheld
   calls, but stopped the run immediately. Outrein now permits one fresh, small
   step within the original run's remaining step/time budget. All pending calls
   and received partial text are excluded from that attempt's context; received
   text remains in the diagnostic trace. A second exhaustion remains incomplete.
   This is runtime recovery, not a claimed fix to the model's internal generation
   mechanism. No server installation or weights were patched.
2. **Shell syntax:** the prior trace contained the same unterminated Python string
   four times. The command was already malformed when generated; Outrein did not
   corrupt its quotes. Generic repeat feedback arrived after execution and failed
   to change the next attempt. Syntax failures now receive specific tool feedback
   and a static app-authored system reminder: inspect source, check delimiters,
   or use a quoted heredoc. The most recent identical syntax-failed call is not
   executed again. It remains a failed attempt for the existing loop guard.
   Outrein never guesses, rewrites or automatically executes a corrected command.

The shell diagnostic is based on stderr and a failed exit. Ordinary assertion
failures, permission denials and timeouts retain their existing handling. Reads
preserve the failure cache; successful potentially mutating operations invalidate
it. Configured hooks bypass suppression because they can rewrite a later command.
These choices allow actual repairs while avoiding repeated side effects.

## Qualification

| Task | Previous integration | Recovery integration |
| --- | ---: | ---: |
| Visible discount fix | 1/2 | 2/2 |
| Visible configuration question | 1/2 | 2/2 |
| Visible CSV conversion | 2/2 | 2/2 |
| **Visible total** | **4/6** | **6/6** |
| Reused held-out pagination bug | 2/2 | 2/2 |
| Reused held-out aggregation feature | 2/2 | 2/2 |
| Reused held-out configuration question | 1/2 | 2/2 |
| **Reused held-out total** | **5/6** | **6/6** |
| **Primary total** | **9/12** | **12/12** |

Every primary result finished, passed its configured public check and passed the
independent evaluator: coding 8/8, questions 4/4. Frozen binary, source and fixture
hashes match the pre-run manifest. Tool-argument marker auditing found no references
to the private evaluator paths; this is not an adversarial isolation guarantee.

The first visible question naturally exhausted its output budget. The single
recovery was used, and the run passed after six total model steps in 183.9 seconds.
The other successful runs took 28.3–58.8 seconds. Four reused held-out runs had
syntax failures (1, 3, 3 and 2); the model changed the failing commands and completed
within the original budgets. No identical syntax call needed suppression in these
natural runs. The largest run used 18 model steps, below the frozen 25/30 limits.

Two **separate fault-injected live-model probes** also passed. They are not added
to the 12-run score:

- A synthetic capped response proposed a write. The native adapter discarded it;
  Qwen3-Coder then completed a fresh file task and passed a real artifact check.
  The discarded write never executed. Three model requests were forwarded to the
  real OMLX server after one injected response; total 16.2 seconds.
- Two injected responses proposed the same syntax-failed command, which appends a
  marker before failing. The native loop executed it once, returned a failed
  suppression result for the duplicate, then Qwen3-Coder recovered and passed the
  artifact check. The marker contained exactly one append. Four real model requests
  followed two injected responses; total 19.6 seconds.

### Limits of the evidence

These are six small, reused synthetic tasks, each repeated twice, not a fresh
held-out benchmark or proof of general autonomous reliability. Random workspace
paths, shared-machine conditions and model variability limit causal comparison.
The previous screen also contained an initial memory-pressure failure; the new
run began with Ollama unloaded and a passing native smoke test. Do not attribute
all three additional passes solely to the code changes.

The within-run trace establishes a successful natural generation recovery; the
shell runs and fault-injection probe establish useful shell recovery behavior.
Checks, sandbox permissions and bounded exits remain necessary. Recovery may add
latency and total generated tokens: the 8,192 limit is **per model step**, while
all attempts share the original run deadline and step limit. It does not recover
planning/delegated or text-only loops, change sampling, or solve memory pressure.

Full rows, settings, hashes, diagnostics and probe results are in
[the evidence](omlx-recovery-evidence.json). The prior report remains unchanged.
The frozen executable, isolated databases and replay scripts are preserved at
`~/.codex/evals/outrein/2026-12-21-omlx-recovery/`.

## Engineering review and fixed qualification scope

Reuse the existing streaming adapter, output-cap detection, step/time limits,
repeat guard, shell sandbox, trace recording, verification tracker and benchmark
runner. No acceptance fixture changes, model replacement or UI redesign.

The prior question trace repeated an unchanged Python inline command with an
unterminated string literal four times. The tool preserved the command faithfully;
generic repeat feedback arrived after execution and did not explain a repair.
The generation failure was an unclosed repeated tool envelope that consumed the
entire output cap. The runtime correctly rejected it but offered no fresh step.
The separate initial all-exclamation reply coincided with memory pressure; its
upstream generation mechanism is unproven and is not treated as fixed.

Implement one output-limit recovery per top-level tool run, sharing the original
step and wall-clock budgets. Discard all pending calls and keep partial output in
the trace only. Only received text can be retained; raw envelopes withheld by OMLX are not available to the client. The next request gets a small-step instruction and clean history.
A second exhaustion, cancellation, content filter, transport error, or exhausted
step budget must not trigger another recovery. Planning and delegated loops retain
their existing stop behavior; text-only runs do not auto-retry.

For shell/interpreter syntax errors, attach specific guidance on reading source,
checking delimiters and using a quoted Python heredoc. Do not rewrite or execute
an inferred repair. Cache the most recent syntax failure only within this turn:
identical attempts return an explicit failed/not-reexecuted result and still count
toward the existing repeat guard. Successful potentially mutating tools invalidate
the cache; reads preserve it. Dynamic hooks bypass suppression because they can
rewrite commands. Ordinary test failures, permission denials and timeouts are not
classified as syntax failures. A shell command may have performed earlier side
effects before an interpreter fails; suppression prevents repeating them and
does not undo the original execution. The contract fixture appends a marker
before the syntax error and proves that marker is written exactly once.

Architecture tradeoff: one extra model attempt may increase token consumption,
but can recover a useful run without silently extending the run budget. Quality:
one small state helper reuses the repeat guard; no command guessing or fuzzy tool
repair. Performance: duplicate syntax errors avoid process launches; no extra
inference is requested for ordinary successful steps.

```text
model step -> explicit/usage-inferred output limit
  -> discard calls + partial answer from future context (trace retained)
  -> tools enabled + budget left + not cancelled + recovery unused?
       yes -> one fresh step -> existing tool/acceptance path
       no  -> incomplete, failing exit; no check can bless the partial output
shell call -> syntax error -> specific guidance + remember command/result
  -> same command again -> failed/not-executed -> existing repeat counter
  -> changed command or successful mutation -> ordinary approved execution
  -> repeated failures -> existing loop stop, never verified
```

Regression contracts cover successful recovery with real artifact checks, repeated
exhaustion, exhausted shared steps, cancellation during recovery, unchanged failed
checks, exactly-once execution of syntax-failed commands, corrected heredoc execution
and bounded duplicate loops. Native tests cover suppression invalidation and partial
reply exclusion. Full native and HTTP suites run before model qualification.

Not in scope: changing frozen acceptance/oracle checks, increasing output/context
limits, changing temperature, automatically rewriting shell commands, resetting the
model during inference, solving upstream model degeneration, or fresh held-out
claims. No root TODOS.md or CLAUDE.md was present in the prior review.

Freeze the new binary after tests. Run Qwen3-Coder on the same visible 01/06/08 and
three reused held-out fixtures, twice each: 32,768 context, 8,192 output tokens per
step, temperature 0, thinking off, two acceptance retries, original step limits and
600-second deadlines. Compare against the preceding 4/6 visible + 5/6 reused-held-out
screen; retain all failures. Check memory headroom and smoke-test before launching.

## Automated checks

- Native suite: **883 passed, 0 failed, 6 ignored**.
- HTTP CLI suite: **47/50 passed**, including all six new recovery contracts.
- Remaining HTTP failures are unchanged: generic OpenAI modality discovery and
  separate-reasoning activity preservation for OpenAI and Ollama.
- The older length-stop contracts now exercise exhaustion of the single recovery
  allowance; they still require incomplete status, no pending writes and no check.
- A native file-write/read-back smoke test passed before the scored cohort.

The [machine-readable evidence](omlx-recovery-evidence.json) contains the frozen
before/after rows and recovery diagnostics. No frontend files were changed in
this iteration; the new notices use the existing agent event UI.
