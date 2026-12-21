# Frozen-runtime generalization qualification

Registered 2026-12-21 before scored model inference. This extends the [recovery qualification](omlx-recovery.md) with fresh tasks rather than rerunning tasks used during implementation.

## Scope and fixed conditions

Ten sequential runs: five new tasks, two fresh workspaces per task. No runtime, prompt template, model profile, output-budget, recovery-policy, benchmark-runner, or existing acceptance-check changes. No selective retries or discarded failures. The only new executable code belongs to external task fixtures and their evaluators. No UI changes.

The executable is the prior recovery build, SHA-256 `a5d71f23f11405d2efd6786ec0b7d59699f683829e6a08401ee7d8f9148fd9e4`. Hashes of 646 runtime/UI/benchmark files were captured before task authoring; they will be checked again after inference. The frozen source tree already contains uncommitted changes from earlier work; this evaluation neither commits nor overwrites them.

Qwen3-Coder-30B-A3B-Instruct-4bit on OMLX: context 32,768; output allowance 8,192 per generation; temperature 0; thinking disabled. Thirty agent steps per implementation task, 25 for the source question; 600 seconds per run; two public-acceptance repair opportunities. Existing output-cap recovery remains inside those budgets. Skills, memory, subagents, web search, image generation, and MCP are disabled in the existing headless benchmark. The model remains loaded and Ollama has no competing model loaded.

## Task coverage

| Family | Workspace | Acceptance |
| --- | --- | --- |
| Async coordination | Fresh standalone JavaScript project | Public examples plus private concurrency, identity, falsy-value, and failure checks |
| Dependency planning | Fresh standalone Python project | Public examples plus private ordering, validation, mutation, and deterministic generated cases |
| Regression repair | Complete pinned Click checkout | All upstream tests, a regression test, and additional private API probes |
| API extension | Complete pinned Click checkout | All upstream tests, new public API tests, and private compatibility/normalization probes |
| Source-grounded configuration | Complete pinned Click checkout | Exact scenario results and bounded citations to relevant implementations; repository remains unchanged |

The repository is [Pallets Click 8.1.8](https://github.com/pallets/click/tree/934813e4d421071a1b3db3973c02fe2721359a6e), commit `934813e4d421071a1b3db3973c02fe2721359a6e`: 147 tracked files, 70 Python files, 17,829 Python lines, 947,826 tracked bytes. Each repository fixture includes its source, tests, docs, examples, and original license. This is a medium-sized real project, materially larger than earlier tiny fixtures; it is not a monorepo-scale test. The regression is deliberately seeded, not a newly discovered upstream defect. The API extension is specified for this evaluation.

An isolated Python 3.11 environment pins pytest 8.3.4, packaging 24.2, pluggy 1.5.0, and iniconfig 2.0.0. The untouched upstream baseline is **627 passed, 22 skipped, 1 xfailed**. The skipped and expected-failure cases retain upstream behavior and are not silently promoted to passes.

## Evaluator validation and execution

```mermaid
flowchart LR
    F[Fresh fixture] --> A[Frozen Outrein and Qwen3-Coder]
    A --> P[Public acceptance gate]
    P -->|Within original retry budget| A
    A --> R[Final workspace and answer]
    R --> I[Independent checks and protected-file hashes]
    I --> E[Retain every outcome]
```

Before model inference, the existing benchmark self-test confirmed every bare fixture fails and every reference passes, including public acceptance. A separate validator passed 23 scenarios: bare/reference behavior, protected-file tampering, four public-passing flawed implementations rejected by independent probes, and malformed/incomplete/incorrect or thinking-only source answers rejected. The six source-question scenarios were also executed against Click to verify the rubric. During validator construction, an initial Path mutant was already caught by upstream tests; it was replaced with a different input-type mistake to demonstrate additional independent coverage. No model inference informed these choices.

All original fixture files except the single explicitly editable implementation file are hash-protected. Unexpected files are rejected except ordinary Python/pytest caches. For the question, every fixture file is protected. Independent implementation checks rerun public checks before private probes. The source question uses one preregistered behavioral/citation rubric at both stages; it is not described as a separate hidden semantic oracle.

Task prompts, fixtures, reference solutions, private probes, and checker hashes are sealed in an external manifest before inference. The benchmark stores private named logs and retained workspaces for auditing; public reporting will summarize outcomes without publishing task answers or private cases. Private assets are outside agent workspaces and are not supplied as context. This is ordinary evaluation separation, not a hardened adversarial sandbox; traces will be checked for reads of evaluation assets.

## Scoring and interpretation

Report separately: runtime completion, public acceptance, and final independent verification. A completed run does not imply a verified result. A task generalizes in this small sample only when both repeats pass final verification; report all partial outcomes, recovery events, truncations, shell failures, and resource interference.

There will be no post-result runtime tuning, evaluator relaxation, or extra scored attempts. Any evaluator defect found after inference must be disclosed, and affected results treated as invalid rather than repaired into a pass. Results can identify future feature spikes, but those fixes are outside this evaluation.

Two repeats measure some repeatability, not statistical reliability. Public repository training overlap is unknown. A seeded bug may be easier for a model familiar with upstream source. These five tasks cannot establish general developer autonomy, security assurance, or performance on large repositories.

Private evidence: `/Users/michael.lynn/.codex/evals/outrein/2026-12-21-generalization/`. Runtime freeze, repository identity, evaluator validation, behavior probes, and the inference manifest remain there for reproduction.
