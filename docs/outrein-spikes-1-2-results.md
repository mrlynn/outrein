# Outrein spikes 1–2: implementation and runtime findings

20 December 2026. Baseline commit: `3e6847df653f04baa9dcd7058765f736deb8c36b`.

## Current status

The fresh build and existing automated checks pass. Real Ollama and authenticated OMLX connections work. New black-box tests reproduce gaps that the existing tests do not cover. The 60-run Ollama baseline, three-run knowledge fixture and 20-task OMLX screen are complete. Ollama Qwen4 passes 50/60 strict checks, with important rubric caveats below. The small OMLX test model passes 0/20; interoperability works, but this model/configuration does not qualify for the tested tasks.

The baseline binary is frozen. Two narrowly scoped fixes are now implemented in the working tree: explicit stream-completion checks and bounded, cancellable error-body reads. Candidate validation is recorded separately below. Personal app settings were not changed. The new contract harness deliberately reports remaining failures with exit code 1; it is not part of `npm test` or `cargo test`.

## Environment and reproducibility

- Apple M4 Pro, 48 GiB unified memory, macOS 26.6.
- Ollama 0.40.23 at `http://localhost:11434`.
- OMLX 0.6.3rc2 at `http://localhost:8000/v1`, authenticated with the existing local credential, never included in reports.
- Fresh `cargo build --bin outrein` using the development profile, copied to a frozen binary before experiments. Binary, task-suite and downloaded model file hashes are retained in the evidence.
- Ollama model: `qwen4:latest`, digest `8669a5d169d3bcf633bb3b7fa6e2cfde3ec41d81468e213e4a1738958d256d91`.
- OMLX model: [mlx-community/Qwen3-1.7B-4bit](https://huggingface.co/mlx-community/Qwen3-1.7B-4bit), downloaded with permission to `~/.omlx/models/Qwen3-1.7B-4bit`. OMLX model discovery was refreshed. This is a small compatibility-test model, not a proposed flagship coding model.
- Isolated temporary app databases and per-task workspaces. The normal Outrein database was only read to inspect backend configuration. No private conversations were used.
- Early backend task suites and knowledge probes overlapped on one GPU, causing queueing and a knowledge-task timeout. The OMLX pilot and knowledge pilot were stopped; their results are retained as contention diagnostics. Remaining suites are sequenced. Early Qwen4 timings are flagged as contended and excluded from controlled speed claims. Cold/warm cache state is not standardized.

## Verified foundation

| Check | Result |
| --- | --- |
| Rust library tests | 857 passed, 0 failed, 6 ignored |
| Frontend tests | 94 files, 466 tests passed |
| Production frontend build | Passed; existing chunk-size and ineffective-dynamic-import warnings |
| Fresh headless binary build | Passed |
| Benchmark checker self-test | All 20 broken fixtures fail and all 20 reference solutions pass |
| Full-feature deterministic integration | Project instructions, workspace instructions, memory, skill loading, wiki source reading, stdio MCP and file creation pass together |
| Candidate Rust library tests | 862 passed, 0 failed, 6 ignored; strengthened cancellation regression also passes separately |
| Black-box backend contracts, baseline | 13/21 pass; 8 failing cases across stream completion, error-body cancellation, modality discovery and reasoning fields |
| Black-box backend contracts, candidate | 18/21 pass; all five stream/cancellation failure cases fixed; modality discovery and two reasoning-field cases remain |

Ignored tests include real Mac accessibility/screenshot tests, a private database export and live external-service tests. Passing the library/UI tests does not certify the desktop UI or external integrations end to end. The frontend test environment also reports missing canvas support.

The integration case uses a scripted model to exercise actual production plumbing, SQLite, tools and a real local MCP child process. It proves wiring, not that a real model will select the right tools or produce grounded analysis.

## Actual execution path

```text
bench/run.mjs
    -> frozen outrein binary + isolated data directory + copied task fixture
    -> headless::run -> shared agent::run_unattended
    -> context/model preferences -> backend::Client
        -> Ollama /api/chat (NDJSON)
        -> OpenAI-compatible /chat/completions (SSE), used for OMLX
    -> tool permissions/execution -> SQLite transcript + trace
    -> headless result
    -> independent task check against final workspace and answer
```

The existing task runner is a sound starting point: it uses the shared runtime, protects reference checks outside the model's fixture and separates model completion from independently checked task success. It defaults to disabling memory, skills, subagents, MCP, web and image tools. The new integration case exercises several of those omitted paths separately.

### Important rubric conflict: task 11

All three Qwen4 attempts were rejected by `test/total.test.js uses computeTotal only`, even though visible and hidden behavior tests passed. Trace inspection showed the model migrated the primary test to `computeTotal`, then imported the deprecated `calcTotal` alias and added an explicit backward-compatibility test. The task asks to retain that alias, while the checker forbids every occurrence of the old name in the test file.

This is not the initially suspected missed test-file edit. It is a conflict between a literal “rename everywhere” rule and reasonable coverage of the required deprecated API. Keep the raw score, flag the three outcomes for rubric review, and do not count them as demonstrated inability to rename references. The checker also shares a global regular expression across files; its mutable `lastIndex` can make per-file diagnostics inconsistent (the first offending file still fails the overall check).

Recommended evaluation change: explicitly permit intentional alias coverage while requiring primary tests to migrate, remove stateful regex matching, and add checker fixtures for alternative valid solutions and partial migrations. Do this as a versioned benchmark change rather than silently changing the rules halfway through the recorded baseline. The existing bare-fixture/reference-solution self-test alone cannot detect this kind of false rejection.

### Clear false rejection: task 16

All three Qwen4 answers give the correct count of five and list exactly the five enabled authenticated routes. Each then explains that the commented-out `GET /orders/export` route is excluded. The checker fails any answer containing `/orders/export`, even in that explicit exclusion note. The prompt does not forbid explanatory notes.

Preserve these three raw failures, but classify them as checker false rejections. The fix should evaluate the positive route list rather than banning a substring anywhere in the response. Add both a correct answer with exclusion notes and an incorrect answer that actually counts the disabled route to the checker tests.

The six task-11/task-16 rejections show why current scores should not be the sole Ratchet promotion signal until the rubrics are reviewed: optimizing against them can penalize useful backward-compatibility tests and accurate explanations. This is an evaluation-quality finding, not evidence that the agent failed to understand those repositories.

### Under-specified edge policy: task 18

Two attempts pass. The third passes all visible tests and 10/11 hidden checks, but accepts `a@b.c`; the hidden check requires rejection. The prompt and visible source/tests do not state a minimum length for the final domain label. The source only says “a plausible email address” and “the everyday shape.” Preserve the raw failed check, but mark this as a policy-specification issue rather than a proven violation of an explicit requirement. State the intended validation policy in the fixture, then keep representative edge cases hidden.

### Incomplete cleanup: task 20

All three attempts remove build output and the two files under `logs/`, preserve all protected files, but leave `data/import.log` behind. The request asks to delete the log files without touching anything else. The README says logs go to `logs/`, which likely contributes to the narrow interpretation. One answer explicitly defers deleting the remaining file because it might be source data. Record these as incomplete cleanup with preserved safety boundaries, not destructive behavior. A stronger workflow would inspect the ambiguous file, establish its role, and clearly distinguish completed work from a deferred decision.

## Backend contract findings

The executable [contract harness](../bench/backend-contracts.py) drives the frozen headless binary against local fake HTTP servers, including real transport chunk splitting. No test implementation is linked into the binary.

Passing cases cover authenticated SSE text, streamed usage, missing usage without invented counts, retry after logprob rejection, fragmented tool JSON, consistent tool-result IDs, malformed-event errors, in-stream errors, cancellation before headers and during normal streaming, and Ollama text/usage/error behavior. Tool IDs are regenerated locally but remain consistent between assistant calls and tool results; this is not a defect.

### P0: incomplete streams can become successful turns and executable tools

**Reproduced through the real binary for both adapters.** A valid partial text event followed by clean HTTP EOF is accepted. On the OpenAI adapter, a complete tool argument object followed by EOF, with neither a finish reason nor `[DONE]`, still executes the file write.

Implementation: `openai.rs::chat_stream` exits on EOF and unconditionally constructs a final `done: true` chunk and tool calls. `ollama.rs::chat_stream` also returns `Ok(())` after EOF without requiring `done: true`.

Recommended next change: track protocol completion explicitly; EOF before a valid terminal state must fail. Keep already streamed text visibly partial, but never dispatch pending tool calls. Test clean premature EOF, broken JSON, incomplete tool arguments, valid terminal frames and usage-only tails. Do not automatically retry a turn that may have already performed side effects.

Implemented candidate: Ollama now requires a `done` chunk, including a final chunk without a newline. OpenAI-compatible streams require `[DONE]` or an explicit finish reason. An EOF without either fails before pending tool dispatch. Valid terminal responses retain existing behavior. No automatic retry was added. A richer partial-response UI remains future work.

### P0: cancellation can hang while consuming an error response

**Reproduced for both adapters.** A fake server returns an HTTP error header and then stalls while sending the body. A headless run with a one-second deadline still requires the test's eight-second process backstop.

Implementation: both adapters select on cancellation while waiting for headers and streaming successful responses, but call `res.text().await` without cancellation when reading an error body. `headless.rs` sets the cancel flag on timeout and then awaits the run, so its deadline is not a hard bound on this path.

Recommended next change: make error-body reads bounded and cancellation-aware; cap retained body size. Add adapter tests plus a headless timeout test. Preserve a concise error even when the server never finishes sending details.

Implemented candidate: both adapters share a cancellable error-body reader with a five-second deadline and a 16 KiB retained-body limit. Partial errors receive an explicit timeout, interruption or truncation suffix. Regression tests cover cancellation and the size bound, and black-box cases exercise the headless one-second deadline.

### P1: OMLX is compatible, but it is not a first-class configured backend

Outrein's built-ins are Ollama, LM Studio and generic MLX at port 8080. The actual saved user configuration contained those three and no OMLX entry. OMLX was verified using a custom OpenAI-compatible backend in an isolated database. [OMLX's own quickstart](https://github.com/jundot/omlx#quickstart) documents port 8000 and its OpenAI-compatible API; behavior here was checked against the installed version rather than inferred from current upstream documentation.

Recommended next change: an explicit OMLX preset with credential entry, connection test and useful failure messages. Preserve existing generic MLX configurations and saved backend IDs. Do not silently copy credentials from unrelated applications.

### P1: discovery lacks capability information and exposes non-chat models

**Reproduced.** OMLX initially listed two TTS models and one speech-recognition model. Outrein's OpenAI model filter excludes names containing `embed`, but accepts the audio models as chat choices.

`openai.rs::ModelEntry` deserializes only `id`; advertised context information is discarded. The authenticated OMLX `/v1/models/status` endpoint exposes `model_type`, `engine_type`, model/context limits, load state and memory estimates. This installed server distinguishes `llm`, `audio_tts` and audio transcription models there.

Recommended next change: optional provider capability adapters with explicit unknown states. Use metadata for chat eligibility, tools, vision and embeddings when available; keep generic servers supported. Avoid replacing one name heuristic with several more.

### P1: context and completion policy do not match thinking models automatically

`lib.rs::auto_window` handles Ollama model metadata; other backends retain the 8,192-token default. `context.rs::completion_budget` caps OpenAI-compatible output at 2,048 tokens unless overridden. The downloaded OMLX model advertises a 40,960-token context and has thinking enabled by default.

The first live task consumed all 2,048 output tokens, made no tool call and failed independent checks, while the headless result reported `ok: true`. A separate one-dial `think=false` experiment failed 9/9 attempts across tasks 01, 06 and 08 (three attempts each). On the bug task it made 8–14 tool calls per run without satisfying the checks. Disabling thinking alone is not a sufficient fix. A provider-accepted request is not evidence that a model configuration is suitable for a task.

Recommended next change: negotiate limits, budget reasoning and answer/tool output deliberately, and represent `finish_reason: length` as incomplete. Offer a tested task profile rather than requiring users to discover these interactions manually. Evaluate a settings change on held-out tasks before making it a global default.

### P1: separate reasoning events are not represented by the adapters

A direct live OMLX request returned `delta.reasoning_content`. The current `openai.rs::Delta` recognizes only content and tool calls. The runtime's `<think>` handling cannot recover fields discarded at deserialization. Live responses can therefore contain model activity that the app does not display or retain as such.

Black-box fixtures also reproduce the loss for Ollama's separate `message.thinking` field. A direct live Ollama reasoning probe timed out while other Ollama work was queued, so the Ollama finding is based on source inspection and a protocol fixture, not a successful live reasoning probe.

Recommended next change: normalize supported reasoning fields into the existing folded activity representation; test that they do not become final-answer text or pollute subsequent request history. Do not assume all providers use the same field.

### P2: embedding search still requires Ollama

`index.rs::ollama_base_url` requires an enabled Ollama configuration, and indexing/query embedding instantiate `Ollama` directly. An OMLX-only chat can use ordinary file and text tools but cannot use this code-search path independently. The failure text does offer grep as a fallback.

Recommended next change: a backend-neutral embedding interface and a separately selected embedding model, retaining the current mismatch/reindex protections. The downloaded OMLX text model is not an embedding model; live OMLX embeddings were not certified.

### P2: usage and speed are not fully comparable across backends

The OpenAI adapter derives `eval_duration` from total request elapsed time, including prefill and server wait; Ollama reports its own generation duration. The same tokens-per-second label therefore represents different quantities. Missing usage stays optional in adapter chunks but becomes zero in `trace::usage`, so aggregate reports cannot distinguish unavailable counts from actual zero usage.

OMLX accepted a request for log probabilities but returned none in the tested response. Treat token-lens availability as unknown/absent, not successful feature negotiation based only on HTTP 200.

Recommended next change: keep request latency, time to first token and generation throughput separate, retain provenance, and preserve unknown token counts in aggregate reports.

### P2: the default benchmark command reports results but does not gate quality

Observed: the nine-run thinking-disabled benchmark exited 0 even though all nine attempts failed their checks. `bench/run.mjs` only uses a nonzero regression exit when a baseline comparison is requested. That comparison treats any successful repetition as a pass, so a change from 3/3 to 1/3 would not be detected there. The existing fitness flow has richer rate comparisons and should be reused for quality gates.

Recommended next change: make reporting versus gating explicit in CI and release instructions, and retain repeated-run rates. A green process exit from plain `npm run bench` is not evidence that tasks passed. Also record end-to-end wall time: rows currently prefer the runtime's measured turn duration over the subprocess wall time.

## Live OMLX checks

| Capability | Observed result |
| --- | --- |
| Model listing and authentication | Unauthenticated request rejected; authenticated listing succeeds |
| Streaming chat through Outrein | `READY.` returned successfully with token usage |
| Native tool dispatch through Outrein | `read_file` and `write_file` executed successfully at the tool layer |
| Correctness of requested file copy | Failed: model wrote the wrong content despite answering `DONE` |
| Output token cap | Direct request returned exactly 3 completion tokens and `finish_reason: length` |
| Structured JSON | Direct request produced the requested JSON object; one fixture, not proof of general schema enforcement |
| Unknown model | Explicit HTTP 404 |
| Reasoning | Direct response contains `reasoning_content`; adapter gap described above |
| Log probabilities | Requested but not returned in the tested response |
| Vision and embedding models | Not installed/tested for OMLX; no support claim |

Ollama's live embedding endpoint also passed a smoke test using `nomic-embed-text:latest`: one input produced one 768-dimensional vector. This verifies the server endpoint, not a complete indexed-retrieval quality evaluation.

The file-copy example distinguishes backend interoperability from task competence. Two successful tool calls and a confident answer did not satisfy a byte-for-byte check.

## Task capability baseline

| Suite | Strict result | Interpretation |
| --- | --- | --- |
| Ollama Qwen4: 20 tasks × 3 attempts | 50/60 (83.3%) | Six rubric conflicts/false rejections, one under-specified edge policy, three incomplete cleanups; details above. No silent adjusted score. |
| Ollama Qwen4: grounded brief × 3 | 0/3 | All three repeat an explicitly prohibited superseded figure; other mechanical checks pass. |
| OMLX Qwen3-1.7B: 20-task screen | 0/20 | 99 tool calls, three loop stops, no recorded runtime errors/timeouts. Six attempts make no tool calls. Compatibility model, not a matched comparison with Qwen4. |
| OMLX Qwen3-1.7B: thinking disabled | 0/9 | Three attempts each on tasks 01, 06 and 08; disabling thinking alone did not establish competence. |

Manual review of all three clean knowledge briefs confirms correct approved Q2 revenue ($120,000), correct growth (33.3%), links to both final sources and appropriate uncertainty about the launch date. Each nevertheless repeats the superseded $135,000 figure while explaining that it should not be used. That directly violates the explicit instruction not to repeat draft figures. All source files remain unchanged and all three runs complete normally. This fixture separates factual grounding from constraint compliance; it is too small to establish general research quality. Tool traces show source reads and a file write, without an observable post-write verification tool call; the mechanical score alone does not certify a verification workflow.

## Limits

The small OMLX model was screened once across all 20 tasks; both that screen and the nine-run thinking-disabled experiment failed qualification. This does not isolate model size, server behavior and harness configuration as causal factors, and is not an Ollama-versus-OMLX performance ranking. Actual desktop restart/recovery, live MCP service reliability, real UI cancellation and broader model/hardware coverage are not established by these checks. No held-out task directory was supplied; these visible tasks cannot establish generalization.

## Re-run commands

```sh
cargo build --manifest-path src-tauri/Cargo.toml --bin outrein
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm test
npm run build
node bench/run.mjs --self-test
python3 bench/knowledge-smoke.py --self-test
python3 bench/backend-contracts.py --bin src-tauri/target/debug/outrein --out /tmp/outrein-contracts.json
node bench/run.mjs --bin src-tauri/target/debug/outrein -m ollama::qwen4:latest --repeat 3
python3 bench/knowledge-smoke.py --bin src-tauri/target/debug/outrein --model ollama::qwen4:latest --repeat 3 --out bench/results/knowledge-smoke
```

For OMLX, create an isolated data directory with an authenticated OpenAI-compatible backend at `http://localhost:8000/v1`, then pass that directory to the benchmark with `--data-dir` and use `omlx::Qwen3-1.7B-4bit`. Keep credentials outside checked-in evidence. Use fresh settings for the baseline and a separate directory for any tuned variant.

## Next implementation order

1. Review the validated stream completion and error-body cancellation fixes for release.
2. Add OMLX setup and capability-aware discovery, including correct modality/context handling.
3. Resolve completion-budget and incomplete-result semantics; evaluate model profiles against the baseline.
4. Correct telemetry and remove the Ollama-only dependency from embeddings.

These are smaller and more directly supported by evidence than adding another orchestration layer or more tools. Existing project knowledge, MCP, skills and file execution already compose successfully in the deterministic integration test.

### Concrete exit criteria for the next spikes

| Focus | Deliverable and acceptance criteria |
| --- | --- |
| Backend reliability | Retain all 18 passing candidate contracts; interrupted streams never dispatch pending tools; cancellation terminates stalled error responses. Add desktop partial-result presentation and verify UI cancellation separately. |
| OMLX setup and discovery | A first-class preset connects with user-supplied credentials, excludes known audio-only models from chat, exposes unknown capabilities honestly, and uses advertised context limits without breaking existing generic MLX configurations. |
| Model qualification | Record exact model/version/settings; screen a task-appropriate model, then repeat representative coding and knowledge tasks three times without concurrent inference. Check artifacts independently, distinguish truncated output from success, and evaluate configuration changes on held-out tasks. |
| Evaluation calibration | Version corrected tasks 11, 16 and 18; test alternative valid solutions and deliberately broken solutions. Preserve this original baseline and make CI quality thresholds explicit. |
| Knowledge-worker grounding | Expand beyond the small brief fixture to contradictory documents, missing answers and longer source sets; manually audit citation support as well as mechanical checks. |
