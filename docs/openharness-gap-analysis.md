# OpenHarness vs Codex, Grok Build and Claude Code

_Where the app trails three leading coding agents, where it leads, and the five features to build next. Compared as of December 12, 2026._

OpenHarness is local-first and built for learning how a harness and a model behave together, so a competitor feature is not automatically a gap. Most of what it lacks is shared plumbing: plan mode, hooks, subagents, a headless runner and image input. The evaluation layer is where it stands alone.

> **Takeaway:** The app already matches the three on tools, MCP, sandboxing, approvals, checkpoints and local-model support. Build plan mode, a headless runner, hooks, image input and subagents next, and make each one a dial you can test.

## Contents

- Coverage at a glance
- Feature matrix
- Where OpenHarness already leads
- Missing features, ranked
- Other tools worth a look
- Repo check
- Sources

## Coverage at a glance

_Counts the capability rows in the first thirteen groups. ✗ means nothing found in official docs, not proof of absence._

| Product | ✓ built in | partial | ✗ or unverified | Built in |
|---|---|---|---|---|
| OpenHarness | 23 | 6 | 27 | 23 of 56 |
| Codex | 39 | 9 | 8 | 39 of 56 |
| Grok Build | 40 | 7 | 9 | 40 of 56 |
| Claude Code | 39 | 10 | 7 | 39 of 56 |

On the learning rows, OpenHarness has 8 of 8. Codex has 0, Grok Build 0 and Claude Code 0.

## Feature matrix

_✓ built in · partial · ✗ nothing found · ? could not verify. Bracketed IDs such as [Cx8] point to the Sources section. The OpenHarness column comes from the repo; PR #26 is counted as landed._

### Agent loop and tools

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Tool-calling agent loop | ✓ · loops until it has an answer; each call is a card | ✓ · reads, edits, runs commands [Cx8] | ✓ · reads, plans, edits [Gb2] | ✓ · gather, act, verify loop [Cl20] |
| File search and edit tools | ✓ · list_dir, glob, grep, read_file, search_replace, write_file | ✓ · [Cx8] | ✓ · [Gb2] | ✓ · file ops and search [Cl20] |
| Shell commands | ✓ · run_shell, 60 s timeout | ✓ · [Cx8] | ✓ · runs under permissions [Gb6] | ✓ · Bash tool [Cl20] |
| Web access | partial · fetch_url only, no search | ✓ · --search for live web search [Cx8] | ✓ · web search, can be disabled [Gb3] | ✓ · search and fetch [Cl20] |
| Code intelligence (LSP diagnostics) | ✗ · none found | ? · not found in docs | ? · not found in docs | partial · type errors and go-to-definition via plugins [Cl20] |
| Local semantic code search and repo map | ✓ · search_code with Ollama embeddings; capped repo map in prompt | ? · not documented | ? · not documented | ? · not documented |
| Per-step fast and heavy model routing | ✓ · planning and reads on fast model, edits on heavy | ? · not documented | ? · not documented | partial · a subagent can pin a cheaper model [Cl2] |

### Context and memory files

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Project instructions file | ✓ · AGENTS.md or OPENHARNESS.md in the workspace | ✓ · AGENTS.md, global plus project layers [Cx1] | ✓ · AGENTS.md loaded per directory tree [Gb9] | ✓ · CLAUDE.md, also reads AGENTS.md [Cl1] |
| Cross-session memory | ✗ · none; each chat starts clean | partial · local memory store [Cx20] | partial · --experimental-memory flag [Gb3] | ✓ · auto memory notes [Cl1] |
| Context compaction | ✓ · old tool output compacted to fit; think blocks dropped | ? · not verified | ✓ · /compact [Gb13] | ✓ · auto-compact window [Cl15] |
| Context usage meter | ✓ · fill bar by system, tools, history, reply; flags truncation | partial · /status shows token usage [Cx9] | ✓ · /context [Gb13] | partial · context window explainer [Cl25] |
| Resume, fork and export sessions | partial · chats saved; fork from any step; no transcript export | ✓ · codex resume [Cx8] | ✓ · resume, fork, export [Gb10] | ✓ · resume, branch, export [Cl23] |

### MCP and extensibility

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| MCP client | ✓ · stdio and Streamable HTTP, roots, stderr view, paste mcpServers JSON | ✓ · [Cx6] | ✓ · grok mcp add, doctor [Gb2] | ✓ · [Cl7] |
| Skills (reusable instruction folders) | ✗ | ✓ · [Cx7] | ✓ · [Gb8] | ✓ · [Cl8] |
| Plugins and marketplaces | ✗ | ✓ · [Cx7] | ✓ · [Gb8] | ✓ · [Cl19] |
| Lifecycle hooks | ✗ | ✓ · [Cx5] | ✓ · PreToolUse, PostToolUse and more [Gb7] | ✓ · [Cl3] |
| Slash commands | ✗ · ⌘K palette only, no user commands | ✓ · built in; custom prompts replaced by skills [Cx9] | ✓ · [Gb13] | ✓ · custom commands live in skills [Cl8] |
| Saved agent profiles | ✓ · instructions, model, tool allow-list per profile | partial · config profiles [Cx18] | ? · not verified | partial · custom subagents carry prompt and tools [Cl2] |

### Permissions and sandboxing

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Per-tool approvals | ✓ · Allow, Ask or Deny per tool; always-allow on the card | ✓ · approval policies [Cx3] | ✓ · Ask, Auto, Always-approve [Gb6] | ✓ · permission modes [Cl9] |
| Command pattern rules | ✗ · per tool, not per command | ✓ · rules for commands outside the sandbox [Cx22] | ✓ · --allow and --deny [Gb3] | ✓ · permission rules [Cl9] |
| OS sandbox for shell | ✓ · macOS Seatbelt, on by default | ✓ · OS-level, on by default [Cx2] | partial · Seatbelt or Landlock, off by default [Gb5] | partial · bash sandbox, off until enabled [Cl10] |
| Network controls | ? · README names writes only | ✓ · no network by default [Cx3] | ✓ · child network limited by profile [Gb5] | ✓ · asks before new hosts [Cl10] |
| Reviewer model for approvals | ✗ | ✓ · Auto-review [Cx21] | ✓ · auto mode classifier [Gb6] | partial · auto mode [Cl9] |

### Planning and subagents

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Plan mode (plan, approve, execute) | ✗ · router tags a planning step; no plan mode | ✓ · /plan [Cx9] | ✓ · Shift+Tab to Plan [Gb4] | ✓ · [Cl9] |
| Subagents | ✗ | ✓ · [Cx4] | ✓ · parallel subagents [Gb4] | ✓ · [Cl2] |
| Agent-to-agent messaging and workflows | ✗ | ? · not found | ✓ · messaging and dynamic workflows [Gb1] | ✓ · cross-session messaging, agent teams [Cl2] |
| Task goals | ✗ | ✓ · /goal [Cx9] | ? · not found | ? · not found |

### Checkpoints and undo

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Revert the last turn's file edits | ✓ · Revert this turn; snapshots in SQLite, not git | partial · recommends Git checkpoints [Cx8] | ✓ · /rewind [Gb13] | ✓ · /rewind and /undo [Cl4] |
| Rewind the conversation too | partial · fork from a step re-runs on a copy | ? · not found | ✓ · /rewind [Gb13] | ✓ · restore code, conversation or both [Cl4] |
| Review and apply edits per file or hunk | ✓ · changeset review, opt-in per profile or chat | partial · review edits in the IDE [Cx10] | ? · per-hunk not verified | ? · per-hunk not verified |
| Isolated copies for parallel runs | ✓ · bake-off runs each model on its own copy | ✓ · git worktrees [Cx16] | ✓ · --worktree [Gb3] | ✓ · worktrees [Cl18] |

### Git and PR workflow

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Git worktree sessions | ✗ · temp copies only | ✓ · [Cx16] | ✓ · [Gb3] | ✓ · [Cl18] |
| Agent commits and branches | ✗ · no git tools; .gitignore matching only | partial · Git checkpoints in CLI [Cx8] | ✓ · cloud send pushes a branch [Gb1] | ? · not verified |
| Pull request review | ✗ | ✓ · @codex review [Cx15] | ? · not found | ✓ · @claude in PRs [Cl6] |

### IDE integration

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| IDE extension or protocol | ✗ · standalone app | ✓ · [Cx10] | ✓ · JetBrains over ACP [Gb11] | ✓ · VS Code, JetBrains [Cl11, Cl24] |
| Embed the agent in other apps | ✗ | ✓ · app-server [Cx23] | ✓ · ACP over stdio [Gb3] | ✓ · Agent SDK [Cl17] |
| Desktop app | ✓ · native Mac app | ✓ · [Cx25] | ✓ · Agents Window [Gb12] | ✓ · [Cl22] |
| Platforms | partial · macOS 13+ only | ✓ · macOS and Windows desktop [Cx25] | ✓ · macOS, Linux, Windows via PowerShell or WSL [Gb2] | ✓ · terminal, IDE, desktop, web [Cl22] |

### Headless, CI and SDK

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Non-interactive CLI | ✗ · GUI only | ✓ · codex exec [Cx12] | ✓ · grok -p [Gb2] | ✓ · claude -p via Agent SDK [Cl5] |
| Structured output for scripts | partial · card export as JSON or PNG | ✓ · JSON results, including cloud tasks [Cx19] | ✓ · streaming-json [Gb2] | ✓ · [Cl5] |
| SDK or library | ✗ | ✓ · [Cx13] | partial · Agent SDK guides found [Gb19] | ✓ · [Cl17] |
| CI integration | ✗ | ✓ · GitHub Action [Cx14] | partial · headless with an API key in CI [Gb2] | ✓ · GitHub Actions [Cl6] |

### Cloud and background agents

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Cloud agents | ✗ · local-first by design | ✓ · [Cx11] | ✓ · cloud send [Gb1] | ✓ · [Cl12] |
| Hand a local session to the cloud | ✗ | partial · codex exec --cloud [Cx19] | ✓ · & at an empty prompt [Gb1] | ✓ · move sessions between surfaces [Cl12] |
| Steer from a phone | ✗ | ✓ · [Cx24] | ✓ · Remote Control [Gb1] | ✓ · [Cl21] |

### Multimodal input

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Image input | ✗ · none found | ✓ · codex --image [Cx8, Cx17] | ✓ · paste or drag [Gb16] | ✓ · paste or drag [Cl16] |
| Voice | ✗ | ✓ · /voice [Cx9] | partial · Agents Window [Gb17] | ? · not found |

### Model support

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Local models through Ollama | ✓ · first class: pull, load, VRAM fit | ✓ · --oss, built-in ollama provider [Cx9, Cx18] | ✓ · custom OpenAI-compatible models [Gb15] | partial · only through an LLM gateway [Cl14] |
| LM Studio, MLX, llama.cpp, vLLM | ✓ · LM Studio and MLX built in; any OpenAI-compatible server | ✓ · lmstudio provider and custom providers [Cx18] | ✓ · chat_completions and responses backends [Gb15] | partial · gateway [Cl14] |
| Hosted frontier models | partial · any OpenAI-compatible endpoint you add | ✓ · [Cx18] | ✓ · Grok plus third-party models [Gb1] | ✓ · Anthropic API, Bedrock, Foundry, Vertex [Cl15] |
| Tool calling for models without native support | ✓ · native, prompt-based or auto per model | ? · not documented | ? · not documented | ? · not documented |
| Sampling controls | ✓ · num_ctx, temperature, top_p, top_k, seed, num_predict per model | partial · speed modes [Cx26] | partial · --effort [Gb3] | partial · effort levels [Cl15] |

### Observability

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Exact request per model step, with replay | ✓ · Runs debugger: messages, tools, options, counts; fork from a step | partial · OTel logs prompts and tool results [Cx18] | partial · OTel metrics and events [Gb14] | partial · OTel metrics and events [Cl13] |
| OpenTelemetry export | ✗ | ✓ · [Cx18] | ✓ · [Gb14] | ✓ · [Cl13] |
| Usage and cost view | ✓ · tokens per second and counts; cost and energy estimates land with PR #26 | ✓ · /usage [Cx9] | ✓ · /usage [Gb13] | ✓ · [Cl13] |
| Token-level confidence (logprobs) | ✓ · Token lens with alternatives and perplexity | ? · not documented | ? · not documented | ? · not documented |

### Evaluation and learning

| Capability | OpenHarness | Codex | Grok Build | Claude Code |
|---|---|---|---|---|
| Scored probe suites and packs | ✓ · probes, imported packs, repair rate | ✗ · none found | ✗ · none found | ✗ · none found |
| Harness A/B with noise and confound flags | ✓ · Lab: N repeats, mean, spread | ✗ · none found | ✗ · none found | ✗ · none found |
| Side-by-side models, same prompt | ✓ · Compare 2–4 models; bake-off on isolated copies | ✗ · none found | ✗ · none found | ✗ · none found |
| Reproducible experiment cards | ✓ · JSON and PNG, model digest, quant, chip; says similar not identical | ✗ · none found | ✗ · none found | ✗ · none found |
| Hardware leaderboard and VRAM fit | ✓ · tok/s, time to first token, memory, score | ✗ · none found | ✗ · none found | ✗ · none found |
| Failure taxonomy across runs | ✓ · failure atlas and tool-JSON repairs | ✗ · none found | ✗ · none found | ✗ · none found |
| Model fingerprint and family tree | ✓ · radar from your own probes; cited and inferred lineage | ✗ · none found | ✗ · none found | ✗ · none found |
| Prediction mode and guided lessons | ✓ · guess before you run; lessons land with PR #26 | ✗ · none found | ✗ · none found | ✗ · none found |

## Where OpenHarness already leads

### See inside a run

- Runs debugger keeps the exact request for every step, with a landscape of the run, a context meter and fork-from-here.
- Token lens shows logprobs, hesitation spans and a perplexity estimate. No competitor doc mentions it.
- Failure atlas names bad turns: invalid JSON, unknown tool, truncation, repetition.

### Measure instead of guess

- Harness A/B lab repeats a run N times and says whether a gap is inside the noise.
- Probe suites and importable packs score tool calling, JSON, reasoning, code and long-context recall.
- Experiment cards record digest, quantization, chip and memory, and say similar, never identical.

### Know your hardware

- VRAM fit, tok/s, time to first token and memory sit in one leaderboard of your own runs.
- The GGUF guard explains why a repo cannot be pulled and which versions fit.
- Cline also recommends models for your hardware [Cn3]. OpenHarness pairs that with measured scores.

### Learn by doing

- Fingerprint radar and family tree show what a model is and where it came from.
- Prediction mode scores your intuition before the run.
- Guided lessons open the right feature with settings filled in (PR #26).

Other strengths in the harness itself: a prompt-based tool-calling fallback for models without native tools, per-step fast and heavy routing, and sampling controls per model. The competitors expose effort levels, not these. Aider publishes a model leaderboard [Ai4], but it is a public benchmark, not a tool that measures your machine.

## Missing features, ranked

The first five rows are the recommended build order. Effort is rough: S is days, M is a couple of weeks, L is a month or more.

| # | Gap | Why it matters here | Effort | Call |
|---|---|---|---|---|
| 1 | Plan mode | All three competitors have it. Small models often skip planning, so a plan-first switch becomes a dial for Compare and the Lab. The router already labels a planning step. | S | Must-have |
| 2 | Headless runner with JSON output | Re-run probes, labs and cards from a script or cron, for example after every model update. The Rust core already runs them; this adds a command-line entry point. | M | Must-have |
| 3 | Lifecycle hooks (before and after a tool call) | Hooks are the clearest way to teach how a harness is controlled. Runs can show each hook decision, and a hook can fence in a weak model. | M | Must-have |
| 4 | Image input and vision probes | All three accept images. Explore can flag vision-capable local models and a probe can test them. | M | Should-have |
| 5 | Subagents, built as a Lab dial | Context isolation matters most with small windows. A single agent versus a delegating one is a clean A/B. | L | Should-have |
| 6 | Skills and custom slash commands | On-demand instructions suit small contexts. Load a skill or not is another Lab dial. | M | Should-have |
| 7 | Command pattern permission rules | Today approval is per tool. Allow npm test, deny rm -rf is the common pattern in all three. | S | Should-have |
| 8 | Git worktrees and commit on apply | The bake-off already uses isolated copies. Offer worktrees and a commit when a changeset is applied. Skip PR automation. | M | Nice-to-have |
| 9 | Transcript export and chat rewind | Export a run as Markdown for sharing. Fork from a step covers most of rewind. | S | Nice-to-have |
| 10 | Web search tool | fetch_url covers known pages. Search helps research-style tasks, but results vary and make runs less repeatable. | S | Nice-to-have |
| 11 | Windows and Linux builds | Widens the audience. The Seatbelt sandbox would need Landlock and Windows equivalents. | L | Later |
| 12 | Reviewer-model approvals (auto-review) | A fun experiment: can a small model judge whether a command is safe? Not core. | M | Later |
| 13 | OpenTelemetry export | The Runs debugger already serves the local learner. Mainly useful to teams. | S | Skip for our focus |
| 14 | Cross-session memory | Hidden state would confound experiments and weaken reproducible cards. | M | Skip for our focus |
| 15 | IDE extension, cloud agents, phone control, GitHub Action | Each is large, and the app is local-first by design. A protocol server could come later. | L | Skip for our focus |

### Top 5 to build next

1. Plan mode: cheapest of the five, shared by all three competitors, and a new Lab dial.
2. Headless runner: lets probes, labs and cards run from scripts, cron and CI.
3. Hooks: makes harness control visible and testable in Runs.
4. Image input with vision probes: closes the one input gap and extends Explore.
5. Subagents as a Lab dial: turns context isolation into an experiment.

## Other tools worth a look

| Tool | What stands out | Idea for OpenHarness |
|---|---|---|
| Cursor | Cloud agents run in isolated environments and open PRs [Cu1]. Its CLI has plan mode and cloud handoff [Cu2]. | Confirms plan mode as table stakes. Cloud stays out of scope. |
| Aider | Auto-commits every change and /undo reverts it [Ai1]. A repo map [Ai2]. An /architect mode that pairs two models [Ai3]. | Architect plus editor is a ready-made Lab dial. Commit on apply is cheap. |
| OpenCode | Markdown-defined agents with their own permissions and model [Oc1], and LSP feedback after edits [Oc2]. | Per-agent permissions fit the subagent dial. LSP diagnostics may help small models self-correct. |
| Cline | Plan and Act modes [Cn1], checkpoints that keep the conversation [Cn2], and a local-models page that recommends and downloads models for your hardware [Cn3]. | Closest overlap with Explore. Measured scores are the difference. |

## Repo check

_Read from the private repo on main: README, package.json, the source file list, and tools.rs, checkpoint.rs and router.rs. Code search found no matches for the missing items, but its index can lag, so read them as not found._

| Description said | Repo shows |
|---|---|
| Local models through Ollama | Also LM Studio, MLX, and any OpenAI-compatible server such as llama.cpp or vLLM, with an optional API key. |
| Tauri 2, React and MUI, Rust, SQLite | Matches. React 19, MUI 9, Vite. macOS 13+ is the only supported platform. |
| Agent loop, tools, changeset review | Nine built-in tools plus MCP tools. Changeset review exists but is off by default and opt-in per profile or chat. |
| Bake-off on isolated copies | Matches. Models run one after another, each on its own temporary copy. |
| Explore, Compare, Test, Runs, Lab, Token lens, cards, GGUF guard | All present in the README and source: catalog, huggingface, lineage, fingerprint, probes, packs, board, predict, cards, trace, failures, fork, lab, tokens, repro. |
| PR #26 cost, energy and lessons | Not on main yet: the README and code search have no sign of it. Counted as landed, as asked. |
| Not in the description | Turn checkpoints with Revert this turn (SQLite, not git), macOS Seatbelt around run_shell, an MCP client, fast and heavy routing, a verify loop, a code index with search_code, a repo map, prompt-based tool calling, per-model sampling and saved profiles. |
| Not found anywhere | Plan mode, subagents, hooks, skills, slash commands, a headless or CLI mode, git or PR tools, image input, a web search tool, any IDE or cloud integration. |

## Sources

_Official documentation, changelogs and announcements read on December 12, 2026. Where a feature did not appear in these pages, the matrix says so instead of guessing._

### OpenAI Codex

1. [Cx1] AGENTS.md: [learn.chatgpt.com](https://learn.chatgpt.com/docs/agent-configuration/agents-md.md)
2. [Cx2] Sandbox: [learn.chatgpt.com](https://learn.chatgpt.com/docs/sandboxing.md)
3. [Cx3] Agent approvals and security: [learn.chatgpt.com](https://learn.chatgpt.com/docs/agent-approvals-security.md)
4. [Cx4] Subagents: [learn.chatgpt.com](https://learn.chatgpt.com/docs/agent-configuration/subagents.md)
5. [Cx5] Hooks: [learn.chatgpt.com](https://learn.chatgpt.com/docs/hooks.md)
6. [Cx6] Model Context Protocol: [learn.chatgpt.com](https://learn.chatgpt.com/docs/extend/mcp.md)
7. [Cx7] Build skills: [learn.chatgpt.com](https://learn.chatgpt.com/docs/build-skills.md)
8. [Cx8] Codex CLI: [learn.chatgpt.com](https://learn.chatgpt.com/docs/codex/cli.md)
9. [Cx9] CLI commands and flags: [learn.chatgpt.com](https://learn.chatgpt.com/docs/developer-commands.md?surface=cli)
10. [Cx10] IDE extension: [learn.chatgpt.com](https://learn.chatgpt.com/docs/codex/ide.md)
11. [Cx11] Codex Cloud: [learn.chatgpt.com](https://learn.chatgpt.com/docs/cloud.md)
12. [Cx12] Non-interactive mode: [learn.chatgpt.com](https://learn.chatgpt.com/docs/non-interactive-mode.md)
13. [Cx13] Codex SDK: [learn.chatgpt.com](https://learn.chatgpt.com/docs/codex-sdk.md)
14. [Cx14] GitHub Action: [learn.chatgpt.com](https://learn.chatgpt.com/docs/github-action.md)
15. [Cx15] Code review: [learn.chatgpt.com](https://learn.chatgpt.com/docs/code-review.md)
16. [Cx16] Worktrees: [learn.chatgpt.com](https://learn.chatgpt.com/docs/environments/git-worktrees.md)
17. [Cx17] Image inputs: [learn.chatgpt.com](https://learn.chatgpt.com/docs/image-inputs.md)
18. [Cx18] Advanced configuration (providers, OTel): [learn.chatgpt.com](https://learn.chatgpt.com/docs/config-file/config-advanced.md)
19. [Cx19] Changelog: [learn.chatgpt.com](https://learn.chatgpt.com/docs/changelog)
20. [Cx20] Memories: [learn.chatgpt.com](https://learn.chatgpt.com/docs/customization/memories.md)
21. [Cx21] Auto-review: [learn.chatgpt.com](https://learn.chatgpt.com/docs/sandboxing/auto-review.md)
22. [Cx22] Rules: [learn.chatgpt.com](https://learn.chatgpt.com/docs/agent-configuration/rules.md)
23. [Cx23] App server: [learn.chatgpt.com](https://learn.chatgpt.com/docs/app-server.md)
24. [Cx24] Codex on mobile: [learn.chatgpt.com](https://learn.chatgpt.com/docs/mobile.md)
25. [Cx25] Desktop app for Windows: [learn.chatgpt.com](https://learn.chatgpt.com/docs/windows/windows-app.md)
26. [Cx26] Fast and Ultrafast modes: [learn.chatgpt.com](https://learn.chatgpt.com/docs/agent-configuration/speed.md)

### Grok Build (xAI)

27. [Gb1] The new Grok Build CLI: [docs.grok.com](https://docs.grok.com/build/whats-new)
28. [Gb2] Terminal UI overview: [docs.grok.com](https://docs.grok.com/build/overview)
29. [Gb3] CLI reference: [docs.grok.com](https://docs.grok.com/build/cli/reference)
30. [Gb4] Introducing Grok Build (launch post): [grok.com](https://grok.com/news/grok-build-cli)
31. [Gb5] Sandbox: [docs.grok.com](https://docs.grok.com/build/features/sandbox)
32. [Gb6] Permissions: [docs.grok.com](https://docs.grok.com/build/features/permissions)
33. [Gb7] Hooks: [docs.grok.com](https://docs.grok.com/build/features/hooks)
34. [Gb8] Skills, plugins and marketplaces: [docs.grok.com](https://docs.grok.com/build/features/skills-plugins-marketplaces)
35. [Gb9] AGENTS.md: [docs.grok.com](https://docs.grok.com/build/features/project-rules)
36. [Gb10] Sessions: [docs.grok.com](https://docs.grok.com/build/features/sessions)
37. [Gb11] JetBrains (ACP): [docs.grok.com](https://docs.grok.com/build/agents-window/integrations/jetbrains)
38. [Gb12] Agents Window: [docs.grok.com](https://docs.grok.com/build/agents-window/agent/agents-window)
39. [Gb13] Modes and commands: [docs.grok.com](https://docs.grok.com/build/modes-and-commands)
40. [Gb14] OpenTelemetry export: [docs.grok.com](https://docs.grok.com/build/agents-window/enterprise/opentelemetry-export)
41. [Gb15] Custom models: [github.com](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/11-custom-models.md)
42. [Gb16] Attach files, images and paste: [github.com](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/tutorial/03-attach-and-paste.md)
43. [Gb17] Prompting agents: [docs.grok.com](https://docs.grok.com/build/agents-window/agent/prompting)
44. [Gb18] Changelog: [grok.com](https://grok.com/product/build/changelog)
45. [Gb19] OpenTelemetry for the Agent SDK: [docs.grok.com](https://docs.grok.com/build/agents-window/agent-sdk/guides/opentelemetry)

### Claude Code

46. [Cl1] How Claude remembers your project: [code.claude.com](https://code.claude.com/docs/en/memory)
47. [Cl2] Subagents: [code.claude.com](https://code.claude.com/docs/en/sub-agents)
48. [Cl3] Hooks reference: [code.claude.com](https://code.claude.com/docs/en/hooks)
49. [Cl4] Checkpointing: [code.claude.com](https://code.claude.com/docs/en/checkpointing)
50. [Cl5] Run Claude Code programmatically: [code.claude.com](https://code.claude.com/docs/en/headless)
51. [Cl6] GitHub Actions: [code.claude.com](https://code.claude.com/docs/en/github-actions)
52. [Cl7] MCP: [code.claude.com](https://code.claude.com/docs/en/mcp)
53. [Cl8] Skills: [code.claude.com](https://code.claude.com/docs/en/skills)
54. [Cl9] Permission modes: [code.claude.com](https://code.claude.com/docs/en/permission-modes)
55. [Cl10] Bash sandboxing: [code.claude.com](https://code.claude.com/docs/en/sandboxing)
56. [Cl11] VS Code: [code.claude.com](https://code.claude.com/docs/en/vs-code)
57. [Cl12] Claude Code in the cloud: [code.claude.com](https://code.claude.com/docs/en/claude-code-on-the-web)
58. [Cl13] Monitoring (OpenTelemetry): [code.claude.com](https://code.claude.com/docs/en/monitoring-usage)
59. [Cl14] LLM gateways: [code.claude.com](https://code.claude.com/docs/en/llm-gateway)
60. [Cl15] Model configuration: [code.claude.com](https://code.claude.com/docs/en/model-config)
61. [Cl16] Common workflows (images): [code.claude.com](https://code.claude.com/docs/en/common-workflows)
62. [Cl17] Agent SDK overview: [code.claude.com](https://code.claude.com/docs/en/agent-sdk/overview)
63. [Cl18] Worktrees: [code.claude.com](https://code.claude.com/docs/en/worktrees)
64. [Cl19] Plugins: [code.claude.com](https://code.claude.com/docs/en/plugins)
65. [Cl20] How Claude Code works: [code.claude.com](https://code.claude.com/docs/en/how-claude-code-works)
66. [Cl21] Remote Control: [code.claude.com](https://code.claude.com/docs/en/remote-control)
67. [Cl22] Platforms and integrations: [code.claude.com](https://code.claude.com/docs/en/platforms)
68. [Cl23] Manage sessions: [code.claude.com](https://code.claude.com/docs/en/sessions)
69. [Cl24] JetBrains: [code.claude.com](https://code.claude.com/docs/en/jetbrains)
70. [Cl25] Explore the context window: [code.claude.com](https://code.claude.com/docs/en/context-window)

### Cursor, Aider, OpenCode, Cline

71. [Cu1] Cursor cloud agents: [cursor.com](https://cursor.com/help/ai-features/cloud-agents.md)
72. [Cu2] Cursor CLI: plan mode and cloud handoff: [cursor.com](https://cursor.com/changelog/cli-jan-16-2026)
73. [Ai1] Aider git integration: [aider.chat](https://aider.chat/docs/git.html)
74. [Ai2] Aider repository map: [aider.chat](https://aider.chat/docs/repomap.html)
75. [Ai3] Aider in-chat commands (architect): [aider.chat](https://aider.chat/docs/usage/commands.html)
76. [Ai4] Aider LLM leaderboards: [aider.chat](https://aider.chat/docs/leaderboards/)
77. [Oc1] OpenCode agents: [opencode.ai](https://opencode.ai/docs/agents/)
78. [Oc2] OpenCode LSP: [github.com](https://github.com/sst/opencode/blob/c7b35342/packages/web/src/content/docs/lsp.mdx)
79. [Cn1] Cline Plan and Act: [docs.cline.bot](https://docs.cline.bot/core-workflows/plan-and-act)
80. [Cn2] Cline checkpoints: [docs.cline.bot](https://docs.cline.bot/core-workflows/checkpoints)
81. [Cn3] Cline local models: [docs.cline.bot](https://docs.cline.bot/running-models-locally/overview)

### OpenHarness (private repo, read through the GitHub connector)

82. README, layout and roadmap: [github.com](https://github.com/mrlynn/openharness/blob/main/README.md)
83. tools.rs: built-in tool list: [github.com](https://github.com/mrlynn/openharness/blob/main/src-tauri/src/tools.rs)
84. checkpoint.rs: Revert this turn: [github.com](https://github.com/mrlynn/openharness/blob/main/src-tauri/src/checkpoint.rs)
85. router.rs: fast and heavy routing: [github.com](https://github.com/mrlynn/openharness/blob/main/src-tauri/src/router.rs)
