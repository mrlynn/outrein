# OpenHarness

A native Mac app for learning how agent harnesses and local models actually behave. Browse models you have in Ollama and models on Hugging Face, compare them spec for spec, run a small suite of probes, and open any run to see exactly what the harness sent and what came back.

It still runs as a local agent workbench: Ollama, LM Studio, MLX, and any OpenAI-compatible server such as llama.cpp or vLLM, with tools, MCP servers, and side-by-side replies. No cloud model is required.

Built with [Tauri 2](https://tauri.app), React + TypeScript + Material UI, a Rust core, and SQLite for local storage.

## Status

**The original four product steps and local-model phases 1–5 are built** (signing is ready but off until there's a Developer ID).

- **One model picker across servers**: Ollama, LM Studio and MLX (`mlx_lm.server`) out of the box, plus any OpenAI-compatible server you add (llama.cpp, vLLM, …) with an optional API key. Servers that aren't running are skipped
- Streaming chat with markdown rendering and a Stop button; conversations saved to SQLite
- **Agent mode** (the Tools switch): the model can call tools in a loop until it has an answer
  - `list_dir`, `glob`, `grep`, `search_code`, and `read_file` (with line `offset` / `limit`) confined to the chat's workspace folder (no `..` or symlink escapes). Listings and searches skip `.git` and paths matched by `.gitignore`. `search_code` embeds a query with Ollama and returns the closest indexed snippets
  - `search_replace` for an exact, unique snippet, and `write_file` to create or replace a whole file
  - `run_shell` in the workspace (login shell, 60s timeout). On macOS it is wrapped in Seatbelt by default, so it can write only inside the workspace, `/tmp`, and `/dev/null`
  - `fetch_url` for web pages and text
- Context window, temperature, thinking, top_p, top_k, seed, and num_predict are stored per model (like the tool-calling mode). The sampling chip’s advanced fields edit the last four; empty means the model server’s default. The prompt is estimated, older tool output is compacted to fit, and the toolbar shows tokens used / window. The model pill also draws a thin fill of `prompt_eval_count` against `num_ctx`, and says Truncated when Ollama filled the window and dropped the front of the prompt. Ollama is sent those `options` when they are set. OpenAI-compatible servers are sent `max_tokens` (`num_predict` when it is set) and top_p, top_k, and seed when they are set
- **Token lens**: each reply can be read token by token. A faint token was nearly certain. A heavy underline is where the model hesitated, which is usually where it goes wrong. Click or focus a token to see the alternatives the server considered, with a bar and a percent for each. The strip also shows mean confidence, the lowest-confidence spans, and a perplexity estimate. Compare marks the first token where two replies to the same prompt diverge, and each model’s confidence there. Settings → Token lens is on by default. The request sends `logprobs: true` and `top_logprobs: 5` (Ollama since 0.12.11, and OpenAI-compatible servers that support the same fields). A server that rejects the fields is retried once without them. A reply saved without probabilities says so, instead of pretending the model was certain. Only the first 512 tokens are stored, each with its top five alternatives. Picking an alternative and continuing from that token is not offered: `/api/chat` does not resume a partial assistant prefix, and `/api/generate` would drop the chat template, so the continuation would not be the same distribution
- Reasoning inside `<think>` blocks is folded in the transcript and left out of the next request
- `AGENTS.md` or `OPENHARNESS.md` in the workspace is added to the system prompt
- A capped repository map (directory tree and top-level signatures, skipping `.gitignore`, binaries, and lockfiles) is added to the system prompt when a chat has a workspace, so the model can orient before it reads files
- Settings can set a VRAM budget (auto-detected, or a number of GB) and how long Ollama keeps a model loaded (`15m` by default, or until you quit). The model picker shows when an Ollama model is loaded and whether it fits, is tight, or may spill to CPU. Other servers are unchanged when Ollama is not running
- Stop aborts the in-flight model request. A tool call whose JSON does not parse is reported back to the model instead of being run
- **Agent profiles**: save instructions, a default model, tools on/off and an allow-list of tools (including "all tools from this MCP server") as a named profile, then pick it per chat. A profile's tools are the only ones the model sees, and calls to anything else are refused
- **Compare two models side by side**: send one prompt to both, watch them stream, and see tokens/sec, time and tool-call counts for each. Comparisons are saved and grouped in the sidebar, and they use the chat's workspace and profile so both models can work in the same folder
- **Changeset review** (off by default): a profile, or one chat, can stage `write_file` and `search_replace` instead of writing immediately. Later steps in the turn read the proposed files. At the end of the turn you get one review — a file list with +/- counts and each diff — and can apply or reject the changeset, a file, or a hunk. Applying runs the profile's verify command once when one is set. Rejected edits are sent back to the model. Applied edits are checkpointed, so Revert this turn still restores the originals
- **Model bake-off**: pin a prompt, a workspace, and optionally a profile, then run it on two or more local models. Each model gets its own temporary copy of the workspace and they run one after another. Scores (verify, steps, tool calls, diff size, tokens/sec, wall time, errors and tool-JSON repairs) and diffs are saved in SQLite. Applying a winner opens that patch in changeset review against the real workspace
- Every tool call shows as a card with its arguments and result
- Per-tool permissions in Settings: Allow, Ask (approve/deny each call) or Deny. Reads default to Allow; writes, shell and web default to Ask. "Always allow" on an approval card flips a tool to Allow
- **MCP servers** (Settings → MCP servers): add a local stdio server by command line, a remote Streamable HTTP server (URL, headers, bearer token), or paste the `mcpServers` JSON you already use in Claude Desktop, Cursor or VS Code — including `url` entries. The active workspace is advertised as an MCP root, and recent stderr from stdio servers is shown so a failed server can be debugged. Their tools join the built-in ones as `server__tool`, start on Ask, and get the same approval cards. Uses the official Rust SDK, so it works with both the 2026-07-28 stateless protocol and older servers
- **Tool calling for any model**: per model, choose Native (the API's tool calling), Prompt (tools described in the system prompt, `<tool_call>` blocks parsed from the reply) or Auto, which starts native and switches a model to Prompt the first time it reports no tool support
- Follows macOS light and dark mode
- **Explore**: a library of installed Ollama models (`/api/tags`, `/api/show`) and Hugging Face model cards (search, README, `config.json`, GGUF files, license, downloads). Each model has a plain-language page: architecture, parameter count, context length, quantization, an estimated VRAM fit on this machine, chat template, tool calling, and benchmarks copied from the model card with the source named. Short explainers sit beside the cards. Hub pages are cached in SQLite. A GGUF or Ollama tag can be pulled from the detail page
- **Compare**: pick two to four models. A spec table highlights what differs, and the same prompt streams live in each column
- **Test**: a curated probe suite (tool calling, instruction following, reasoning, coding with a Python check, needle-in-a-haystack, structured output, latency, tokens/sec). Results are a scorecard with the raw reply and the harness trace. A model step in that trace has the same Tokens toggle as chat. Probes are JSON or TOML; drop your own into the probes folder next to the database. Bake-off history stays beside the probes. The Lab tab is a harness A/B test: one model, two variants that differ in exactly one dial (system prompt, tool mode, tool-schema verbosity, temperature, top_p, top_k, seed, num_predict, context size, or thinking), the same probes repeated N times. The scorecard shows the mean, the spread, and whether the gap is within that noise. A request diff shows the messages, tools, and options that were sent, and any cell opens both traces in Runs. Experiments are saved and can be rerun or cloned. An override can change more than one dial; the scorecard then says the result is confounded. The Recall tab plants one archive code at 10/30/50/70/90 percent of the way through prompts of 1k, 2k, and 4k tokens and draws a grid of whether the model repeated the code. It runs in the background, one cell at a time, because those prompts are slow on a laptop, and it can be cancelled. The last grid is kept in settings
- **Runs**: a debugger for a chat, a comparison, a probe, a bake-off, a fork, or a lab trial. Lanes show setup, model turns, tool calls, results, repairs, and verify, sized by duration. A transport steps through the run (← →, and space to play). Each model step keeps the exact messages, tool schemas, and options that were sent, plus Ollama's prompt and eval counts. A context meter shows system, tools, history, and reply against `num_ctx`, and flags a prompt Ollama truncated. Fork from a model step edits the system prompt, a message, a tool result, the temperature, top_p, top_k, seed, or num_predict, and re-runs from there on a temporary copy of the workspace, so the real folder changes only when you stage the result for changeset review. A repair opens the raw model text (first bad character marked), what the schema expected, and what the harness sent back. The Failures filter collects those across runs. The Test scorecard shows a repair rate. Runs saved before a step kept its full request are marked rebuilt and cannot be replayed exactly

Tool calling works best with models that support it natively, such as Qwen 3, Llama 3.1+, Mistral and GPT-OSS. Models without native tool calling use the prompt-based fallback.

## Using it

The window follows your Mac: light or dark appearance, your accent colour, and a translucent sidebar. Every command is in the menu bar, and these are the ones worth learning:

| Shortcut | Does |
| --- | --- |
| ⌘K | Command palette: actions, models, profiles and chats |
| ⌘1 … ⌘5 | Explore, Compare, Test (Probes, Bake-off, and the Lab tab), Runs, Chat |
| ⌘N / ⇧⌘N | New chat / new comparison |
| ⇧⌘M | Choose model |
| ⇧⌘T | Turn tools on or off |
| ⌘L | Write a message |
| ⌘. | Stop generating |
| ⌥⌘↑ / ⌥⌘↓ | Previous / next chat |
| ⌘F | Search chats |
| ⌃⌘S | Show or hide the sidebar |
| ⌘, | Settings |
| ← / → | Previous / next step, on the Runs debugger |
| Space | Play or pause the Runs debugger |

When the agent asks to run a tool, Return allows it once and Esc denies it. Right-click or double-click a chat in the sidebar to rename it.

![A chat where the agent waits for approval to run a shell command](docs/screenshots/agent-light.png)

## Roadmap

1. ✅ Skeleton app talking to Ollama
2. ✅ Agent loop with built-in tools, approvals and a visible trace
3. ✅ MCP servers as tools, LM Studio and MLX backends, and fallback tool calling for models without native support
4. ✅ Side-by-side model comparison, saved agent profiles, and release builds (unsigned for now)

### Local-model phases

1. ✅ Local search and edits, and context budgeting (window, compaction, per-model sampling)
2. ✅ Fast/heavy routing, turn checkpoints with Revert this turn, and verify loops
3. ✅ Repository map in the prompt, and VRAM-aware Ollama loading
4. ✅ Local code index with `search_code`, macOS Seatbelt around `run_shell`, and MCP over Streamable HTTP with roots and stderr
5. ✅ Optional changeset review, and model bake-off on isolated workspace copies

The app is now organized around learning the harness: Explore, Compare, Test, Runs, and Chat.

## Run it

Prerequisites: macOS 13+, [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) (stable), Xcode Command Line Tools (`xcode-select --install`), and at least one model server running: [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) (start its local server) or MLX (`pip install mlx-lm && mlx_lm.server --model <hf-repo>`).

```sh
npm install
npm run tauri dev
```

Build a `.app` and `.dmg` (unsigned for now):

```sh
npm run tauri build
```

The database lives at `~/Library/Application Support/dev.openharness.app/openharness.db`.

## Releases

Tag a version to build it. Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, then:

```sh
git tag v0.2.0 && git push origin v0.2.0
```

The Release workflow builds Apple Silicon and Intel `.app`/`.dmg` files and attaches them to a **draft** GitHub release for you to review and publish. Builds are ad-hoc signed until Apple Developer ID secrets are added (listed at the top of `.github/workflows/release.yml`), so people must click "Open Anyway" in System Settings › Privacy & Security on first launch.

## Layout

```
src/                 React + MUI frontend
  api.ts             Typed wrappers around the Rust commands
  App.tsx            Main window: Explore, Compare, Test, Runs, and Chat
  useAgentRun.ts     Hook that runs the agent for one chat and tracks its events
  components/        Sidebar, model library, probes, inspector, chat, profiles, settings
src-tauri/src/
  lib.rs             Tauri commands and app state
  catalog.rs         Model cards, plain-language summaries, spec rows, Hub cache
  huggingface.rs     Hugging Face search, model cards, config, and README benchmarks
  probes.rs          Probe definitions (JSON/TOML), scoring, and the probe runner
  trace.rs           Harness timeline: full request per step, recorded while a chat runs, or rebuilt from messages
  failures.rs        Names a bad model turn: invalid JSON, unknown tool, bad arguments, truncation, repetition, ignored instructions
  fork.rs            Re-runs a saved model turn on a temporary workspace copy and links the branch
  agent.rs           Agent loop: stream, run tools with approvals, repeat
  context.rs         Token estimates, context-window compaction, sampling prefs
  think.rs           `<think>` blocks: stream them folded, omit them from history
  ignore.rs          `.gitignore` matching for list, grep, glob, the repo map, and the code index
  repo_map.rs        Capped workspace tree and top-level signatures for the system prompt
  index.rs           Workspace code index: chunk, embed with Ollama, store in SQLite, `search_code`
  tools.rs           Built-in tools, workspace sandboxing, macOS Seatbelt for the shell, permissions
  mcp.rs             MCP client: stdio and Streamable HTTP, workspace roots, stderr capture
  backend.rs         Model servers config, `backend::model` keys, listing across servers
  ollama.rs          Ollama client (model list, loaded models, embeddings, NDJSON chat, keep_alive)
  openai.rs          OpenAI-compatible client (SSE streaming, tool-call reassembly)
  prompt_tools.rs    Prompt-based tool calling for models without native support
  profiles.rs        Agent profiles and per-chat tool allow-lists
  router.rs          Fast/heavy model choice for a step
  verify.rs          When to run a profile's verify command, and how its output is shown
  checkpoint.rs      Snapshots taken before an edit, and Revert this turn
  diff.rs            Unified diffs and hunk apply/reject
  changeset.rs       Pending review: stage, read-through, apply or reject, verify after apply
  bakeoff.rs         Sequential model bake-off on temporary workspace copies
  lab.rs             Harness A/B lab: one dial, repetitions, scorecard, saved experiments
  tokens.rs          Token log probabilities, confidence stats, divergence, and the recall-map generator
  db.rs              SQLite schema, migrations and queries
```

The frontend never talks to Ollama or runs tools directly. Model calls, the agent loop, tools and permission checks all live in the Rust core.

## Tests

```sh
npm run build                                       # type-check + bundle the UI
npm test                                            # Vitest, including the token lens, the scrubber keys, the failure atlas, and the lab scorecard
cargo test --manifest-path src-tauri/Cargo.toml     # Rust tests, incl. agent runs against a fake Ollama and a fake MCP server (needs python3)
                                                    # Changeset review, bake-off, Hub fixtures, the probe runner, traces, and forks use no network
```

## License

MIT
