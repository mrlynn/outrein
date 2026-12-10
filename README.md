# OpenHarness

A native macOS agent harness for open-weight models. It runs against models you already have locally (Ollama today; LM Studio and MLX next) and is growing into a full agent workbench with tools, MCP servers and side-by-side model comparison.

Built with [Tauri 2](https://tauri.app), React + TypeScript + Material UI, a Rust core, and SQLite for local storage.

## Status

**Step 1 of 4: skeleton app.** What works now:

- Lists the models installed in your local Ollama, with size and parameter count
- Streaming chat with markdown rendering and a Stop button
- Conversations and messages saved to SQLite and restored on launch
- Tokens per second shown after each reply
- Configurable Ollama URL (Settings, gear icon)
- Follows macOS light and dark mode

## Roadmap

1. ✅ Skeleton app talking to Ollama
2. Agent loop with built-in tools (files in a chosen folder, shell, fetch URL), each gated by an approve/deny prompt, with a visible trace of every step
3. MCP servers as tools, LM Studio and MLX backends, and fallback tool calling for models without native support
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

## Layout

```
src/                 React + MUI frontend
  api.ts             Typed wrappers around the Rust commands
  App.tsx            Main window: model picker, chat, composer
  components/        Sidebar, message bubble, settings dialog
src-tauri/src/
  lib.rs             Tauri commands and app state
  ollama.rs          Ollama client (model list, NDJSON chat streaming)
  db.rs              SQLite schema, migrations and queries
```

The frontend never talks to Ollama directly. All model calls go through the Rust core, which is where the agent loop and tool permissions will live.

## Tests

```sh
npm run build                                       # type-check + bundle the UI
cargo test --manifest-path src-tauri/Cargo.toml     # Rust unit tests, incl. a fake Ollama stream
```

## License

MIT
