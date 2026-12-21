# OMLX tool-name and truncation integration fixes

Outrein now uses explicit, request-scoped wire names for Qwen3-Coder's file-search
tools on the OMLX preset, and rejects output-budget exhaustion even when OMLX
reports `tool_calls`. The UI, canonical tool implementations, saved tool names,
acceptance criteria and generation settings are unchanged.

The rerun recorded **zero malformed-name dispatch errors, down from 16**, and
confirmed the new truncation guard against a real OMLX response. Overall task
acceptance remains **9/12**. This validates the integration behavior, not a broad
model-reliability gain or readiness for an autonomous default.

## Qualification results

| Task | Previous Qwen3-Coder | Patched integration |
| --- | ---: | ---: |
| Visible discount fix | 2/2 | 1/2 |
| Visible configuration question | 1/2 | 1/2 |
| Visible CSV conversion | 2/2 | 2/2 |
| **Visible total** | **5/6** | **4/6** |
| Reused held-out pagination bug | 2/2 | 2/2 |
| Reused held-out aggregation feature | 2/2 | 2/2 |
| Reused held-out configuration question | 0/2 | 1/2 |
| **Reused held-out total** | **4/6** | **5/6** |
| **Primary total** | **9/12** | **9/12** |

A pass still requires finished execution, passing public acceptance and passing
the independent evaluator. The three rejected runs were all **incomplete and
unverified**, with failing CLI exits. No failure was labelled verified.

- The first discount run began with a separate Ollama model occupying about
  28 GiB alongside Qwen3-Coder's 16.8 GiB. OMLX throttled and eventually emitted
  8,192 exclamation marks; Outrein stopped without tools or checking. Memory
  pressure coincided with the degeneration; causation is not proven. With the
  user's authorization, the Ollama model was unloaded. Its normal API unload
  timed out, so its worker was sent SIGTERM and confirmed gone. Once the OMLX
  request finished and the server was idle, Qwen3-Coder was reloaded and its
  regenerable inference cache cleared. A smoke check passed before resuming.
- The first visible question hit 8,192 tokens with an unclosed tool envelope.
  OMLX reported **`tool_calls`**, yet Outrein stopped after **one model step,
  zero dispatched tools and no acceptance check**. This is the live regression
  proof of the new usage-based guard. The envelope began with the advertised
  `search_text`; the name workaround does not prevent repetitive generation.
- The first reused held-out question reached the loop guard after repeated
  failing shell calls, including four results reporting syntax errors. Its
  acceptance check never ran. This remains a model/task-execution weakness.

A separately registered **supplemental discount run passed in 34.2 seconds**
after recovery. It is not substituted into the primary score. Primary coding
runs scored 7/8, questions 2/4; the supplemental coding run adds a separately
reported 1/1. All original failures remain in the evidence.

Six successful canonical `grep` calls occurred in the primary rerun. No scored
run invoked `glob`; its alias is covered by streaming/nonstreaming model probes
and the full CLI contract. Zero malformed dispatches is therefore narrower than
proof that every possible tool-name generation is reliable.

The first run took 513.8 seconds inside Outrein, with additional runner wall time
while further launches were paused for server recovery. Do not compare that wall
time to the earlier baseline. Other successful primary runs took approximately
16–96 seconds. This is six small synthetic tasks repeated twice, with random
workspace paths and a shared machine. The former held-out tasks are now
regressions, not fresh evidence of generalization. Acceptance rubrics were not
loosened. Frozen fixture and binary hashes match, and the tool-argument marker
audit found no references to private evaluator paths (not a sandbox guarantee).

The prior report remains unchanged. Full before/after rows, probes, root-cause
boundaries, hashes, tests, resource/recovery details and supplemental results are
in [the evidence](omlx-integration-fixes-evidence.json). Private replay scripts,
isolated databases and the frozen executable are in
`~/.codex/evals/outrein/2026-12-21-omlx-fixes/`.

## Scope and engineering review

Reuse the existing OpenAI-compatible adapter, canonical tool dispatch, completion
gate and qualification runner. Change only the adapter and regression contracts;
keep the refined UI, tool implementations and acceptance rubrics unchanged.
No root TODOS.md or CLAUDE.md is present.

Architecture: advertise `search_text` / `find_paths` on OMLX Qwen3-Coder requests
for canonical `grep` / `glob`; map only exact, offered aliases back. The raw
model generation reproduces `ggrep`; adding a namespace did not prevent it.
This is a scoped interoperability workaround, not a claim to fix model weights.
Generic OpenAI servers and other OMLX model families retain their names.
Conflicting custom tool names disable that alias rather than creating ambiguity.

Code quality: one request map drives definitions, assistant call history and
response translation. Tool IDs, arguments, results and saved canonical history
remain intact. Unknown names remain unknown; no fuzzy correction is allowed.
A short system note reconciles aliases with existing tool instructions.

Completion: OMLX 0.6.3rc2 server.py replaces the original finish reason with
`tool_calls` whenever it extracts a tool. Outrein conservatively treats completion
usage at or above the actual request cap as `length`, regardless of finish label.
Explicit `length` also withholds calls. Missing usage cannot prove exhaustion;
existing finish-reason and interrupted-stream guards still apply. A response that
finishes exactly on the cap may be conservatively rejected.

Performance: no extra inference requests; a small wire-name map and instruction
note per step. The budget estimate reserves space for that note. Keep one live
qualification at a time; do not reload the server during inference.

```text
canonical tools + history
  -> OMLX AND Qwen3-Coder? -- no --> unchanged request [unit]
  -> offered grep/glob without alias collision? [unit]
  -> wire definitions + wire history + instruction note [unit + CLI contract]
  -> streaming name fragments -> exact inverse map [unit + CLI contract]
       unknown/unoffered name -> unchanged -> rejected [unit + CLI contract]
  -> finish reason + trailing usage
       explicit length OR usage >= actual cap [unit, below/at/above boundary]
         -> discard calls -> incomplete -> no check, exit 3 [CLI contract]
       below cap -> normal call dispatch [unit]
       missing usage -> retain explicit server reason [unit]
       interrupted stream -> error, no dispatch [existing unit + CLI contract]
```

Not in scope: modifying the installed OMLX distribution, changing model weights,
raising budgets, loosening acceptance checks, citation feedback improvements,
new UI, sampling-profile tuning or claiming fresh held-out generalization.

## Frozen regression rerun

Run the same Qwen3-Coder model and settings as the prior qualification:
32,768 context, 8,192 output tokens per step, temperature 0, thinking disabled,
two check retries, original task step limits and 600-second task deadlines.
Run visible tasks 01/06/08 twice and the three previous held-out tasks twice.
Those tasks are now regression fixtures, not a fresh held-out evaluation.
Compare against 5/6 visible and 4/6 prior held-out passes. Preserve all outcomes.

## Reproduction and automated validation

Direct local API probes with temperature 0 and a 128-token budget returned:

| Advertised name | Streaming result | Nonstreaming result |
| --- | --- | --- |
| `grep` | `ggrep` | `ggrep` |
| `outrein_grep` | `outrein_ggrep` | `outrein_ggrep` |
| `search_text` | `search_text` | `search_text` |
| `find_paths` | `find_paths` | `find_paths` |
| `read_file` | `read_file` | `read_file` |

The streaming `ggrep` arrives in one already-malformed name fragment. A raw
`/v1/completions` request using the local chat template also emits
`<function=ggrep>`. Known-good XML parsing and deterministic tokenizer / streaming
detokenizer roundtrips preserve `grep`. This rules out Outrein fragment assembly
and the chat-tool parser for this reproduction; the exact upstream generation or
tokenization mechanism is not yet proven. The advertised-name workaround is
therefore deliberately narrow and should be revisited after upstream fixes.

Native validation: **881 passed, 0 failed, 6 ignored**, including all **16 adapter
tests**. CLI HTTP contracts: **41/44 passed**, including all three new cases:
wire-name roundtrip/unknown-name rejection, disguised tool truncation, and
disguised text truncation. The three failures are the same pre-existing generic
OpenAI modality-discovery and OpenAI/Ollama separate-reasoning activity failures;
they are not declared expected passes or hidden by the suite.

New contract cases can be rerun with:

```sh
python3 bench/backend-contracts.py --bin src-tauri/target/debug/outrein \
  --case omlx-wire-tool-names --case omlx-hidden-length-tool \
  --case omlx-hidden-length-text --out /tmp/omlx-contracts.json
```

Machine-readable [evidence](omlx-integration-fixes-evidence.json) includes probes,
fingerprints, contract results and the retained before/after outcomes. The
installed OMLX source was inspected but not patched. Qwen3-Coder remains loaded;
Ollama is still running with its model unloaded, ready to reload on its next request.

