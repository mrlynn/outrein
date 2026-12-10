# OpenHarness

A native macOS agent harness for open-weight models. It runs against models you already have locally (Ollama today; LM Studio and MLX next) and is growing into a full agent workbench with tools, MCP servers and side-by-side model comparison.

Built with [Tauri 2](https://tauri.app), React + TypeScript + Material UI, a Rust core, and SQLite for local storage.

## Status

**Step 3 of 4, part 1: MCP servers.** (Part 2 adds LM Studio, MLX and fallback tool calling.)

- Lists the models installed in your local Ollama, with size and parameter count
- Streaming chat with markdown rendering and a Stop button; conversations saved to SQLite
- **Agent mode** (the Tools switch): the model can call tools in a loop until it has an answer
  - `list_dir`, `read_file`, `write_file` confined to the chat's workspace folder (no `..` or symlink escapes)
  - `run_shell` in the workspace (login shell, 60s timeout)
  - `fetch_url` for web pages and text
- Every tool call shows as a card with its arguments and result
- Per-tool permissions in Settings: Allow, Ask (approve/deny each call) or Deny. Reads default to Allow; writes, shell and web default to Ask. "Always allow" on an approval card flips a tool to Allow
- **MCP servers** (Settings → MCP servers): add any local stdio server by command line, or paste the `mcpServers` JSON you already use in Claude Desktop, Cursor or VS Code. Their tools join the built-in ones as `server__tool`, start on Ask, and get the same approval cards. Uses the official Rust SDK, so it works with both the 2026-07-28 stateless protocol and older servers
- Models without tool support in Ollama fall back to plain chat with a notice
- Follows macOS light and dark mode

Tool calling works best with models that support it natively, such as Qwen 3, Llama 3.1+, Mistral and GPT-OSS. Step 3 adds a prompt-based fallback for models that don't.

## Roadmap

1. ✅ Skeleton app talking to Ollama
2. ✅ Agent loop with built-in tools, approvals and a visible trace
3. 🚧 MCP servers as tools; next: LM Studio and MLX backends, and fallback tool calling for models without native support
4. Side-by-side model comparison, saved agent profiles, signed release builds

## Run it

Prerequisites: macOS 13+, [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) (stable), Xcode Command Line Tools (`xcode-select --install`), and [Ollama](https://ollama.com) running with at least one model pulled.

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
  App.tsx            Main window: model picker, chat, composer
  components/        Sidebar, message bubble, tool call card, settings + MCP servers
src-tauri/src/
  lib.rs             Tauri commands and app state
  agent.rs           Agent loop: stream, run tools with approvals, repeat
  tools.rs           Built-in tools, workspace sandboxing, permissions
  mcp.rs             MCP client: start stdio servers, list and call their tools
  ollama.rs          Ollama client (model list, NDJSON chat + tool-call streaming)
  db.rs              SQLite schema, migrations and queries
```

The frontend never talks to Ollama or runs tools directly. Model calls, the agent loop, tools and permission checks all live in the Rust core.

## Tests

```sh
npm run build                                       # type-check + bundle the UI
cargo test --manifest-path src-tauri/Cargo.toml     # Rust tests, incl. agent runs against a fake Ollama and a fake MCP server (needs python3)
```

## License

MIT
