# Model qualification and completion semantics

## Scope

This is a visible-fixture qualification spike, not a certification of general
coding or knowledge-work ability. Model availability, valid tool transport,
finished execution and correct artifacts are separate claims.

Test machine: Apple M4 Pro, 48 GiB unified memory, macOS 26.6. Inference uses the
installed authenticated OMLX 0.6.3rc2 at localhost. The downloaded model is
[mlx-community/Qwen3-8B-4bit](https://huggingface.co/mlx-community/Qwen3-8B-4bit),
roughly 4.3 GiB, stored in `~/.omlx/models/Qwen3-8B-4bit`. OMLX advertises a
40,960-token context window. Exact revision and configuration fingerprints are
in the accompanying evidence JSON. No personal Outrein configuration was changed;
each experiment uses an isolated database and disposable workspaces.

## Experimental design

1. Freeze the existing OMLX-capable CLI before completion changes. Compare output
   caps of 2,048 and 8,192 on exactly the same three fixtures: a discount boundary
   bug, a cross-file configuration question, and CSV-to-JSON transformation.
   Temperature 0 and thinking enabled are held constant. Each condition runs once.
2. Freeze the new CLI. Run the same three tasks twice with an 8,192-token cap,
   temperature 0 and thinking disabled. This is a separate configuration screen,
   not an attribution of all differences to the new runtime. Server caches and
   deterministic sampling also mean repeats are not independent statistical trials.
3. Run two source-grounded decision briefs with that candidate profile and two
   more with thinking enabled. Checks
   cover final-versus-draft revenue, arithmetic, source links, uncertainty, word
   count and unchanged inputs. Save the actual briefs for inspection.

All inference runs are sequential. This is a shared development machine with
compilation/tests active during some runs, so timings are indicative rather than
isolated performance measurements. Temperature 0 was chosen for this controlled
screen; sampling parameters have not been exhaustively tuned. Tests use native tools, memory/skills/MCP/web
and subagents off. Standard benchmark deadlines remain unchanged; the knowledge
fixture has an explicit 180-second deadline. No acceptance rubric was relaxed.
The fixtures were visible during development and were not held out. Earlier
rubric issues in tasks 11, 16 and 18 are outside this screen.

## Runtime changes

- Every run separates execution (`finished`, `incomplete`, `cancelled`, `failed`)
  from configured-check evidence (`notRun`, `passed`, `failed`, `blocked`).
- Only Outrein's configured verification command produces check evidence. Model
  prose and ordinary shell calls cannot manufacture a verified status. Any later
  tool result clears prior evidence, including failed tools that may have side
  effects. The notice says “result unverified” in both absent and stale cases. A pass means only that the named command passed.
- Explicit `length`/`max_tokens` output stops are incomplete. Partial text and
  usage survive; pending native or prompt-parsed tool calls do not execute. The
  same guard covers delegated model loops. Content-filter stops are incomplete.
- Chat uses its existing notice presentation; Runs stores an outcome trace note.
  No new visual layout or controls are introduced.
- `run --require-verified` is an opt-in exit-code gate requiring both finished
  execution and a passed configured check. Existing top-level `ok` describes the
  invocation, not task correctness. See [headless semantics](headless.md#completion-and-verification).
- Explicit output preferences reserve prompt space during compaction and are
  clamped to estimated remaining context, with a 128-token margin. The OpenAI
  transport also caps direct callers. Token estimates are approximate, not a
  tokenizer-level guarantee against server overflow. Unconfigured output defaults
  are not globally raised based on this small screen.
- Benchmark scoring version 2 records artifact acceptance separately from run
  completion and refuses an overall pass for explicit incomplete execution,
  timeouts, step limits, loops or invocation errors. Historical results retain
  their original semantics.

## Qualification results

### Controlled output-budget screen

| Profile | Discount fix | Configuration question | CSV conversion | Accepted |
| --- | --- | --- | --- | --- |
| Thinking on, 2,048 output tokens | Fail, output limit | Wrong variable | Fail, output limit | 0/3 |
| Thinking on, 8,192 output tokens | Pass | Wrong variable and missing default | Pass | 2/3 |

The two small-cap artifact runs explicitly ended with server reason `length`,
used exactly 2,048 output tokens and made no tool calls. The historical CLI still
returned `ok: true`; this is the concrete false-completion case addressed here.
The larger-cap artifact runs ended normally and passed the unchanged independent
checkers. They took 159 and 170 seconds; the configuration answer took 78 seconds
and remained wrong (`HTTP_PORT` instead of `INVENTORY_HTTP_PORT`, with default
7319 omitted). Increasing output space fixes truncation, not grounding.

The larger cap is an allowance, not a target: accepted runs used roughly 4,400
output tokens **across multiple calls**, each with its own cap. Context remained
40,960 throughout. This single-run A/B is directional evidence, not a stable
success-rate estimate.

### Repeated thinking-disabled screen

With the new CLI, thinking disabled and an 8,192-token cap, **0/6** runs passed
(two attempts per task). Runs took 23–38 seconds, but speed did not translate to
accepted work: discount tests still failed, configuration answers remained wrong,
and CSV output was incorrect (including an empty array). Every run ended normally
and therefore reported `execution: finished`, while verification remained
`notRun`. The independent artifact checks rejected all six. This is an explicit
live demonstration that “finished” is not a correctness verdict.

The benchmark checks run **after** Outrein exits; they are separate evidence and
cannot retroactively make the app's configured-check status `passed`. Do not
promote the thinking-disabled configuration as a developer default on this evidence.

### Source-grounded briefs

| Profile (8,192-token cap) | Accepted | Time per run |
| --- | --- | --- |
| Thinking disabled | 2/2 | 34.5, 34.9 seconds |
| Thinking enabled | 2/2 | 86.8, 79.3 seconds |

All four briefs passed the mechanical checks and were inspected directly. They
correctly report approved Q2 revenue of $120,000, 33.3% growth over $90,000 in Q1,
links to both final sources, and no approved launch date. No superseded draft
figure appeared, and source files were unchanged. Thinking added latency without
a measured benefit on this one small fixture. All runs reported finished and
unverified inside Outrein; the independent post-run checks supplied the evidence.

These are four repetitions of one visible task, **not four distinct tasks**. The
thinking-disabled briefs were identical. More varied and genuinely held-out
sources are needed before generalizing the result.

### Validation

- Rust: **876 passed, 0 failed, 6 ignored**.
- Frontend: **471 passed**; TypeScript and production build passed.
- Native CLI build passed after clearing regenerable compilation caches when the
  disk filled. Model files and personal application data were retained.
- Backend contracts: **27/30 passed**, including all eight new completion, gate,
  verification and budget cases. The three unchanged failures are separate
  reasoning-field activity (OpenAI and Ollama) and generic OpenAI modality
  filtering without metadata. OMLX metadata filtering remains green.
- All 20 benchmark fixture self-tests passed; knowledge fixture self-tests passed.
- Formatting and whitespace checks passed. After the final notice-copy change,
  all three completion tests and three final-binary CLI smoke contracts passed.

The eight new black-box cases cover OpenAI text/tool output limits, Ollama output
limits, an unverified CLI gate, passed/failed/blocked profile checks, and oversized
output-budget clamping. Rust tests additionally cover a model falsely claiming
verification, partial-answer retention, pending-tool suppression, verification
retry exhaustion and stale evidence after failed tools.


## Operating recommendation

For further **supervised developer trials** with this model, start with thinking
on and an explicit **8,192-token output cap**, retaining the discovered 40,960-token
context limit. Use a profile with the project's real test command and
`--require-verified` for unattended callers. Do not use `ok: true` or a model's
completion prose as acceptance criteria. No global generation preference or
personal setting was changed by the experiments.

The faster thinking-disabled profile is not suitable as a general coding default
on this evidence. Its successful brief fixture warrants more knowledge-work
qualification, with varied sources and independent acceptance checks, before any
broader recommendation. Two successful briefs on the same visible fixture are
not evidence of general factual reliability.

The next capability spike should focus on grounded file exploration and explicit
task acceptance checks: tracing configuration across files, checking generated
artifacts rather than stopping at a promise to continue, and preserving source
provenance in knowledge work. More output space alone cannot solve these failures.

[Sanitized evidence](model-qualification-evidence.json) contains model revision,
weight/configuration fingerprints, binary hashes, per-task results and contract
checks. Local detailed logs and briefs are under `bench/results/qualification-*`.
The final build differs from the frozen model-test binary only in the unverified
notice wording and its assertion; both source fingerprints are retained. The
final wording avoids implying that a now-invalidated earlier check never ran.
