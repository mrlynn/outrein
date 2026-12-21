# Grounded exploration and task acceptance

## Diagnosis from recorded developer failures

The prior Qwen3-8B/OMLX run traces show three distinct problems:

- The configuration question used `search_code` without an embedding model, then
  answered from grep snippets. It never read the helper that adds the environment
  prefix or the JSON defaults. It asserted `HTTP_PORT` instead of the actual
  composed variable and omitted or guessed the default.
- Discount-fix attempts read source and tests but ended with promises to inspect
  more code, leaving the boundary bug unchanged.
- CSV attempts repeatedly searched already-read input, then either promised to
  convert it or wrote an incorrect artifact. A normal model stop did not imply
  task completion.

Semantic-search preparation failures were also reported as successful tool calls.
Existing profile verification only ran after direct file edits, so it could not
catch a run that never made its requested change or validate a read-only answer.

## Engineering review: scope and reuse

The user requested implementation and repeated qualification. The minimal change
reuses the existing agent loop, tool permissions, model-independent verification
runner, retries, completion states, trace notes and CLI gate. The core touches six
Rust files, including one small grounding module; benchmark and contract tests
are separate support changes. No UI redesign or new agent orchestration service
is introduced. No AGENTS/CLAUDE/TODOS files were found in this checkout beyond the
instructions supplied in the conversation.

The runtime now:

1. Offers semantic search only when its existing index preparation succeeds;
   an unavailable explicit call returns failure rather than fabricated success.
2. Gives a search-only answer one bounded reminder to read relevant definitions,
   follow imported helpers/defaults and cite supporting paths. This is guidance,
   not proof of complete source coverage.
3. Gives obvious closing promises to perform more work at most two follow-ups
   after tool use. Repeated promises end incomplete. With an explicit task check,
   acceptance feedback takes precedence over this heuristic. Plans and ordinary
   tool-free chat are not generally treated as incomplete work.
4. Accepts caller-owned `run --check COMMAND --check-retries N` (default 2, max 10).
   The check runs even without edits and implies the existing verified exit gate.
   It overrides the profile check for that turn only; saved profiles are unchanged.
5. Provides the final answer through `OUTREIN_ANSWER_FILE`, a private temporary
   file removed after the check or cancellation. Model text is never interpolated
   into the shell command. Existing permissions, command rules and shell policy
   still apply, including in `--no-tools` chat mode.
6. Rejects model-originated calls to the internal `verify` tool. Only the app-run
   check can execute it, so copied history cannot bypass the checker attempt cap.
7. Shares the turn's model-step and repeated-call limits across acceptance repair
   rounds. Cancelling a configured check drops its process future and removes the
   temporary answer input.

## Test map and failure modes

```text
search_code prerequisites -> absent: not offered + failed explicit call [HTTP contract]
grep snippets -> answer -> one source-reading follow-up -> read_file [unit + HTTP contract]
closing work promise -> bounded retries -> incomplete [unit + HTTP contract]
--check -> caller command + final answer file
         -> pass: finished + check passed + exit 0 [HTTP contract]
         -> fail without edits: feedback -> bounded repair [HTTP contract]
         -> failed retry cap: check failed + exit 3 [HTTP contract]
         -> denied: blocked + no command execution [HTTP contract]
         -> cancel: cancelled + input cleanup + exit 3 [HTTP contract]
         -> review rejection: check actual workspace, not staged proposal [HTTP contract]
         -> model answer containing shell syntax: treated as data [HTTP contract]
         -> model copies internal verify: refused, cannot execute a different command [HTTP contract]
         -> repeated repair: original step cap still applies [HTTP contract]
public task checks -> bare fixtures fail / reference passes / protected mutation fails [Python test]
```

Search reminders store at most twelve bounded paths and show at most six. They do
not execute hidden reads, broaden folder access, recursively traverse imports or
claim that a successful `read_file` establishes every fact. Promise recognition
is intentionally narrow and heuristic; explicit task checks remain the stronger
mechanism. Check success is only as meaningful as the command the caller chose.
The command is not a security boundary against an adversarial agent with broad
filesystem/shell permissions; keep important evaluators outside writable workspaces.

## Not in scope

- A language-server or cross-language dependency graph: larger than needed to
  address search-only answers; source reads continue through existing tools.
- Model-generated acceptance commands: the model must not choose its own yardstick.
- General-purpose proof of factual correctness: an exit-zero check is scoped evidence.
- Default model/sampling changes or a visual redesign: preserve comparability and UI.
- Existing separate-reasoning and generic modality diagnostic gaps: independent work.

No new TODO backlog file was added; remaining limitations and follow-on work are
recorded here rather than expanding this implementation.

## Qualification design

Compare the same visible developer fixtures (01, 06, 08) against the prior frozen
baseline. Keep OMLX Qwen3-8B-4bit, 8,192 output tokens, temperature 0 and thinking
mode fixed within each comparison. Run each task twice without acceptance feedback,
then twice with it. An additional thinking-enabled screen runs each task once
with the final acceptance checks; it is a separate configuration comparison. Runs are sequential with isolated databases and fresh workspaces. Timings are
indicative on a shared development machine; caches and workspace paths differ,
and temperature 0 did not produce identical work across attempts.

The opt-in benchmark `--acceptance-checks` mode exposes **public, task-specific**
checks during repair: the existing public `npm test`, a configuration-behavior
check derived by observing environment lookups, and CSV expectations derived with
a CSV parser from the task input. Protected input hashes are recorded before each
run. Feedback does not publish the question's expected variable/default values.
The unchanged original benchmark check still runs independently afterward.

Assisted and unassisted results are reported separately. These fixtures were
visible during development; they are not held out. Task-specific feedback is an
additional intervention, not evidence that the model's unaided ability improved.

## Validation and experimental revisions

- Final runtime: **878 Rust tests passed**, 6 ignored; native CLI build passed.
- Frontend: **471 tests across 95 files passed**; TypeScript and production build passed.
- Final backend contracts: **38/41 passed**, including all eleven new contracts.
  The unchanged failures concern generic OpenAI modality metadata and separate
  reasoning-field activity on OpenAI/Ollama.
- All twenty existing benchmark fixture self-tests passed. Public acceptance
  self-tests confirm bare-fixture failure, reference success, rejection of
  protected-input edits and rejection of facts that appear only in thinking tags.
- Formatting/whitespace checks passed. Unsupported acceptance fixtures are rejected
  before a model run begins.

An early model attempt was affected by disk exhaustion during a concurrent native
rebuild. The entire attempt, including its earlier successful trials, is excluded
from the main comparison. Only this checkout's regenerable Rust build artifacts
were cleared; a clean build without debug symbols recovered sufficient space.
The replacement runs use fresh databases. The original logs remain under
`bench/results/grounding-qwen3-8b-unassisted-disk-interrupted`.

An initial assisted screen then revealed the model copying the internal `verify`
call from history. Those calls never emitted app-authored verification evidence,
but they could execute the checker outside its attempt counter. The final runtime
rejects such calls and explicitly says verification is automatic. A black-box
regression attempts to invoke an alternative command and confirms it is refused,
with no side effect or false pass. That exploratory screen is recorded separately.
The clean unassisted trials never invoked verification and retain the same common
runtime behavior; guarded assisted trials use the final binary. Both revisions'
source and binary fingerprints are retained in the evidence.

## Results and interpretation

All screens use OMLX Qwen3-8B-4bit with an 8,192-token output budget. Counts below
require both the independent benchmark result and the runtime completion gate.

| Condition | Discount fix | Configuration answer | CSV conversion | Total |
| --- | ---: | ---: | ---: | ---: |
| Prior baseline, thinking off, unassisted | 0/2 | 0/2 | 0/2 | 0/6 |
| Grounding changes, thinking off, unassisted | 0/2 | 1/2 | 0/2 | 1/6 |
| Final runtime, thinking off, acceptance checks | 0/2 | 2/2 | 0/2 | 2/6 |
| Final runtime, thinking on, acceptance checks | 1/1 | 0/1 | 0/1 | 1/3 |

The final thinking-off screen produced two check passes and four check failures.
Both accepted answers passed the independent evaluator; all four failed artifacts
were rejected with exit code 3. No failed artifact was falsely accepted in this
six-run screen. The benchmark log calls gate failures “error”; these runs finished
normally at the transport level and failed their configured acceptance criteria.

The two accepted configuration answers read the defaults, constants and config
loader. Both passed on their first acceptance attempt: this screen therefore does
not establish successful repair from acceptance feedback. Each of the four failed
tasks exhausted three checks. Discount attempts either left the boundary unchanged
or introduced incorrect arithmetic; CSV attempts produced incorrect output. More
source reads alone did not reliably translate into correct actions.

The thinking-enabled screen passed **1/3**. The discount fix changed the threshold
correctly and passed public plus independent hidden tests in 74.1 seconds. The
configuration answer guessed `INVENTORY_PORT`, read no source files and exhausted
three acceptance attempts in 88.5 seconds. The CSV run used the wrong header case,
failed subsequent replacements and reached its 8,192-token output limit after
372.6 seconds; it produced no final JSON artifact. Outrein marked that run
**incomplete / check not run**, withheld pending tool calls and returned exit 3.
It did not time out. A larger budget is not justified by this repetitive failure.
The thinking-mode pass also succeeded at its first check; no final live screen
here demonstrates a failed-check-to-pass repair, although deterministic contracts
verify that repair path. Across the nine final assisted trials, all three accepted
results passed the independent evaluator, and all six unsuccessful results were
rejected. This is observed agreement on these fixtures, not a general guarantee.

The exploratory assisted revision also passed 2/6, but remains separate because it
predates the internal-check guard. The disk-interrupted attempt is excluded entirely.

The practical improvement is stronger evidence at the completion boundary, with
modest and inconsistent task success on this small visible set. Keep this model
supervised and require task-specific checks for developer actions. Neither fast
mode nor a normal model stop qualifies as reliable autonomous completion.

Next qualification should use a stronger tool-using model and fresh, held-out
repositories, retaining independent checks and recording failure classes. Grounding
should next be evaluated by whether answers cite and follow the actual definitions,
not simply by counting successful file reads. Do not raise retry limits as a proxy
for competence; these runs show repeated feedback can still produce wrong actions.

Per-run checks are available through the CLI/shared runtime; GUI configuration is
still through existing profile checks. The refined interface is preserved. See
[headless acceptance checks](headless.md) and the opt-in [benchmark mode](bench.md).
Machine-readable settings, fingerprints, results and contract outcomes are in
[the qualification evidence](grounded-qualification-evidence.json).
