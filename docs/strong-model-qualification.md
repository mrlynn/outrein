# Stronger OMLX model qualification

Qwen3-Coder-30B-A3B-Instruct-4bit fits this 48 GiB Mac and is a substantially
stronger **coding candidate** in this screen. It passed 5/6 original developer
runs and 4/6 newly held-out runs. The gain carried over to both new code-changing
tasks; complete, source-cited question answering remains unreliable under the
frozen acceptance rubric. Keep it supervised rather than making it the general
autonomous default yet.

## Results

| Screen | Qwen3-8B-4bit | Qwen3-Coder-30B-A3B-Instruct-4bit |
| --- | ---: | ---: |
| Original discount fix | 0/2 | 2/2 |
| Original configuration question | 2/2 | 1/2 |
| Original CSV conversion | 0/2 | 2/2 |
| **Original tasks total** | **2/6 (historical)** | **5/6** |
| New Python pagination bug | 0/2 | 2/2 |
| New JavaScript aggregation feature | 0/2 | 2/2 |
| New cross-file configuration question | 0/2 | 0/2 |
| **Held-out total** | **0/6** | **4/6** |

A pass requires finished execution, passing public acceptance and passing the
independent evaluator. The historical visible baseline used a 40,960-token
application context; the new screens use 32,768. Thus the visible comparison is
not a pure model-only ablation. The new held-out comparison uses matching listed
settings, the same frozen runtime and identical fresh fixtures for both models.
Each row represents one small synthetic task repeated twice, not two independent
task types or a large real-repository benchmark.

The candidate passed all eight code-changing runs across the original and new
sets. Its five successful original runs took 21.5–53.0 seconds; successful held-out
runs took 29.8–50.1 seconds. The unsuccessful runs are retained: 318.7 seconds for
the original question, and 203.4 / 50.8 seconds for the new question. No candidate
run timed out or ran out of model steps; two ended at output limits and one
finished with a failed check. No rejected candidate result was labelled verified.

### What the question failures mean

The original question's second attempt produced malformed tool calls and two full
output-budget responses. Its partial output satisfied the answer oracle, but the
completion gate correctly rejected it as incomplete.

For the new question, the first attempt repeatedly contained the expected variable,
default and conversion, but cited only three of the four required source files.
It exhausted its output budget while repairing that citation gap. The second
attempt initially named the wrong variable, corrected the core facts after
feedback, but still supplied only three citations and exhausted its check retries.
The smaller baseline never corrected the variable in either attempt.

These are **strict citation-rubric failures**, not evidence that every candidate
answer's facts were wrong. The public feedback did not identify the missing
citation by name, which limits how actionable it was. The scores remain unchanged;
future checkers should report the specific failed public criterion without
revealing withheld oracle cases. The 4/6 score supports transfer to these new
coding tasks, not blanket reliability for source-grounded knowledge work.

## Practical recommendation and next spikes

Use this installed model as the next supervised developer-model candidate with
the tested 32,768 context / 8,192 output tokens per step / temperature 0 profile.
Its weights occupy about 16 GiB. Preserve explicit task checks and a failing exit
for incomplete work. The model's upstream sampling recommendation differs from
this controlled profile and has not been qualified here.

Before a broader default-model rollout:

1. Reproduce and resolve upstream tool-name fidelity (`grep` becoming `ggrep`),
   then add an interoperability contract. Do not silently alias arbitrary names.
2. Guard output-budget exhaustion even when OMLX reports `tool_calls` instead of
   `length`; test that pending calls are withheld in that case.
3. Make public acceptance feedback identify missing citations and other failed
   criteria, then qualify the upstream sampling recipe on a new frozen task set
   and larger repositories. Raising token budgets alone is not justified by these
   repetitive failures.

The runtime and all held-out files remained unchanged through the scored runs.
A tool-argument audit detected no references to the external evaluator tree,
withheld oracle files or reference answers. This is an audit observation, not an
adversarial isolation guarantee. Full settings, hashes, outcomes, diagnostics and
resource samples are in [the evidence](strong-model-qualification-evidence.json).
The private fixture bundle, frozen binary and reusable validation script are at
`~/.codex/evals/outrein/2026-12-20-strong/`.

## Preregistered scope

Select Qwen3-Coder-30B-A3B-Instruct, MLX 4-bit, for this 48 GiB Apple M4 Pro.
The upstream model targets agentic coding, has 30.5B total / 3.3B active
parameters, and is non-thinking. MLX weights are approximately 17.2 GB.
Sources: [upstream model card](https://huggingface.co/Qwen/Qwen3-Coder-30B-A3B-Instruct)
and [MLX conversion](https://huggingface.co/mlx-community/Qwen3-Coder-30B-A3B-Instruct-4bit).

Freeze the existing grounded-runtime binary; do not tune agent prompts, tools,
retry limits or acceptance criteria in response to qualification outcomes.
Run visible developer tasks 01/06/08 twice with acceptance checks. Add three
fresh external tasks, each twice, and run both Qwen3-8B and Qwen3-Coder on them.
Keep temperature 0, output budget 8,192 per model step, thinking off, two check retries,
the existing task step limits (30, except visible task 06 at 25) and
600-second task deadlines. Use a bounded 32,768-token
application context for both models in this new comparison. Prior visible results
used 40,960; report that difference rather than implying exact equivalence.

Held-out means unseen during prior runtime development, not an external benchmark
or a guarantee of absence from training data. The evaluator author creates these
fixtures; the runtime remains frozen before they are authored. Keep fixtures,
reference solutions and final evaluators outside the repository. Record hashes
before inference. Expose only public checks through acceptance feedback; never
run the independent held-out oracle inside the agent loop. Report visible and
held-out scores separately, with both artifact and completion-gate outcomes.

## Compressed engineering review

### What already exists

Reuse `bench/run.mjs` fixture isolation, external held-out tasks, independent
scoring, redacted reports and the CLI `--check` repair path. Reuse the OMLX adapter
and authenticated local server. No native rebuild or UI change is needed.
The only runner extension is opt-in external `acceptance.mjs` ownership: prepare
an outside-workspace manifest, then execute the public check with the final answer
provided through the existing environment variable.

### Scope and tradeoffs

- Architecture: public acceptance and independent final scoring remain separate.
- Code quality: one preparation helper serves runtime and fixture self-tests.
- Tests: bare fixtures must fail; reference solutions must pass both check layers;
  protected-input edits and plausible wrong solutions must fail. A fake-CLI runner
  integration test checks execution, cleanup and held-out report redaction.
- Performance: one inference job at a time; monitor disk and memory. Clear only
  regenerable qualification-model inference caches before downloading. Record cold
  load costs separately; shared-machine timings are descriptive. All scored runs occur after download and sequentially; shared-machine
  throughput is still not a controlled performance benchmark.

```text
frozen runtime + frozen fixtures + model settings
  -> fresh workspace + outside manifest
  -> model tools -> public acceptance -> bounded repair
  -> execution/check gate
  -> independent withheld evaluator
  -> redacted held-out score + hashes + timing

missing public checker -> fail before inference [runner integration]
wrong/missing artifact -> reject [fixture + mutation checks]
input/test modification -> reject [protected-hash tests]
model output limit/time/steps -> incomplete gate [existing runtime contracts]
report -> no held-out answer/path/check output [runner integration]
```

### NOT in scope

- Runtime changes or post-result tuning: would compromise the held-out comparison.
- Broad model tournament: qualify one plausible stronger tool-using model first.
- New UI or automatic default-model changes: qualification does not imply rollout.

No root `TODOS.md` exists. No additional backlog edits are necessary for this
bounded experiment. User authorization covers model selection and execution;
there are no unresolved implementation decisions requiring a separate approval.


## Fixture validation before inference

All three fresh held-out fixtures fail both check layers in their unfinished form
and pass both with the reference solution. All three reject protected-input
mutations. For the two code-changing tasks, deliberately flawed solutions pass
public tests but fail the independent oracle, demonstrating that final scoring is
not just a duplicate of acceptance. The answer task rejects facts present only
inside thinking tags. All 20 existing fixture self-tests and the prior public
acceptance self-test pass. The new fake-CLI integration test passes with a checker
path containing spaces and a quote, verifies manifest cleanup and report redaction,
and rejects a missing public checker before starting inference.

The native runtime is the exact previously tested binary (878 Rust tests,
471 frontend tests, 38/41 backend diagnostics at that checkpoint). It is not
rebuilt for this experiment. The three prior diagnostic gaps remain out of scope.


## Excluded infrastructure attempt

An evaluator-triggered OMLX admin reload immediately unloaded Qwen3-8B during the
third baseline attempt at 19:19:05 local time. The entire initial baseline screen,
including its first two completed rows, is excluded. It is retained under
`bench/results/strong-omlx-qwen3-8b-heldout-reload-interrupted`. The replacement
uses fresh databases/workspaces and begins after installation; no model reloads
occur during scored inference. Runtime, task hashes, settings and checks remain
unchanged. This was an orchestration error, not evidence of model inability.


## Installed model and interoperability

The MLX download is pinned in evidence to revision
`6e302ea604ad9ab206367e2c501d1571023e7b6d`. All four weight-file hashes match
Hugging Face metadata, and the downloaded non-LFS metadata files match that
revision's Git object identifiers. Weights total approximately **16.00 GiB**
(17.18 GB decimal). OMLX discovers the model as a text LLM with native context
262,144; its configured serving cap for this machine is **32,768**.

The explicit load request completed in 2.28 seconds, after checksum verification
had warmed the filesystem cache; this is not a cold-start benchmark. The real
Outrein file-tool smoke test passed in 12.1 seconds with successful `write_file`,
`read_file`, `run_shell` and app-owned verification calls. OMLX reported roughly
16.8 GiB of model memory and the system reported about 54% memory free during the
initial workload. Server model-memory accounting is not total process memory,
and these short tasks do not constitute a full-context stress test.


## Completion-signaling diagnostic

During visible configuration attempt 2, OMLX logged an unclosed tool-call envelope
with 30,320 withheld characters at the end of an 8,192-token response. It reported
`finish_reason=tool_calls`, despite reaching the requested token cap. The agent
continued and dispatched the complete calls extracted from that response,
including repeated reads and refused calls to an undefined `ggrep` tool. The
server warning described withheld envelope content available for recovery. This observation is
retained in the fixed screen; the final task score is recorded separately.

The existing output-limit guard depends on provider finish reasons. This case
needs a separate regression test and a conservative budget-exhaustion check before
promoting unattended writes. A successful final acceptance check would establish
that task's checked result, not erase the malformed earlier generation.
The upstream model card recommends temperature 0.7; this experiment holds 0 for
comparison. It does not qualify the upstream sampling recipe or establish that
this degeneration occurs under every configuration.


That run ultimately consumed two full 8,192-token steps (16,384 output tokens).
The second response was correctly reported as `length`, and Outrein stopped it
as **incomplete / not verified**, returning exit code 3 after 318.7 seconds. The
original answer oracle found the expected facts in the partial output and passed;
the completion gate correctly prevented that from becoming an overall pass.


## Tool-name boundary diagnostic after qualification

After all scored runs, a bounded direct-API probe offered only a `grep` function.
OMLX returned the complete function name `ggrep` in both streaming and non-streaming
responses. The streaming response contained one name fragment, already `ggrep`;
Outrein did not create the extra character by concatenating fragments. A
`read_file` control returned the correct name in both modes. The synthetic `glob`
probe returned no tool call, while scored traces contained refused `gglob` calls.

The exact source of the name mutation—model output versus OMLX's parser—remains
unresolved. These extra probes are excluded from task scores. This distinguishes
an observed upstream API behavior from an unproven claim about model hallucination
or a client streaming bug. The reusable probe is archived with the private suite.
