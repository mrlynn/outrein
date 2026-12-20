# Changelog

All notable changes to Outrein are written down here. Each release on GitHub uses the section for its version as its notes. Versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

- Add `outrein tui` with a shared agent runtime, terminal-safe capabilities, streamed activity, a multiline composer, model/session pickers, tool details, and interactive approvals.
- Bring Pip into the terminal with sprite/text animations, gestures, an offline comparison preview, tunable global/workspace timings, automatic reload, and an in-session settings panel.
- Prevent concurrent runs in the same conversation across desktop, headless, and terminal clients using an OS-backed session lock.
- Reduce flashing in the native Pip animations.

- Group Dream Journal nights into collapsible weeks, months, and years, with pending-review counts and access to history beyond the latest 60 nights.

- Explore memories, thoughts, and context in a navigable Knowledge graph with expandable connections, readable labels, breadcrumbs, and side-by-side details.
- Review cross-project synthesis ideas, follow their source citations, and turn kept ideas into draft tasks.
- Add the Morning Chronicle and configurable news sources, including Tavily-backed search.

## [0.1.0] - 2026-12-17

The first public release. Outrein is a native Mac agent harness for open-weight models that run on your own machine.

### Highlights

- **Local models, one picker.** Ollama, LM Studio, MLX (`mlx_lm.server`) and any OpenAI-compatible server such as llama.cpp or vLLM. Nothing needs a cloud model.
- **A real agent loop.** Tools for reading, searching and editing a workspace, a shell wrapped in macOS Seatbelt, web fetch and search, MCP servers, skills and slash commands, subagents, and Allow / Ask / Deny approvals you answer with Return or Esc.
- **Projects.** Threads with a project chat, a wiki per project, and folders you approve once.
- **Learn how it works.** Explore models in plain language, fingerprint them on your own machine, compare two to four side by side, run probe suites and harness A/B labs, read every step in the Runs debugger, and follow the built-in lessons.
- **Sleep and Dream.** Overnight, Pip reviews recent work and proposes memory and wiki changes that wait in the Dream Journal for your review in the morning.
- **Ratchet.** An opt-in self-improvement loop with a charter you approve, measured against the current build.
- **Computer use.** The agent can see and press other Mac apps, with pictures, a pointer model and hard limits.
- **Pip.** The engraved companion who lives in the app, the menu bar and the CLI.
- **Headless CLI.** The same binary runs prompts, probes, labs and goals from the terminal and prints JSON. See [docs/headless.md](docs/headless.md).
- **Plugins.** Install skills, slash commands and MCP servers from one folder, in the Claude Code and Agent Plugins layouts.
- **Appearance.** Light, Dark or follow the system, in an engraved, sea-glass look.

### Known limits

- macOS 13 or later only. The app is built as one universal binary for Apple Silicon and Intel.
- No automatic updates yet: download new versions from the Releases page.

[Unreleased]: https://github.com/mrlynn/outrein/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/mrlynn/outrein/releases/tag/v0.1.0
