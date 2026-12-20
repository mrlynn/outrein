# Outrein TUI v1 — implementation proposal

Status: staged approach approved; initial terminal preview implemented.

Implemented: shared event/control boundary, session preparation, per-run terminal capability filtering, staged edit review, OS-backed conversation run locks, Crossterm interface, session commands, interactive approvals and bounded lifecycle handling. See [the terminal guide](tui.md) for invocation and limitations. The original proposal below records the intended milestones; standalone packaging, richer editing and cross-platform validation remain follow-up work.

Validation: the full Rust library suite passes (829 tests; six ignored). A fake-provider pseudo-terminal smoke test covers the executable without using a real model or the user's data.

## Scope challenge

Keep the TUI in this repository. Deliver interactive local-model coding sessions using the existing agent engine, persistence, tools, and approval policies. Do not make a complete Rust workspace extraction a prerequisite.

Recommended first release: `outrein tui` in the existing executable, with implementation in `src-tauri/src/tui/`. Preserve bare executable launch as the desktop app and preserve all current JSON CLI commands. A later standalone terminal executable can default to the TUI.

This revises the initial proposed `crates/outrein-core` / `crates/outrein-tui` layout: source inspection shows that extraction is substantially broader than moving the agent module. Build the interface boundary first, then move it without changing behavior.

The overall work will exceed eight files. Split it into independently reviewable milestones rather than combining runtime extraction, UI, and packaging into one refactor. No TODOS.md was found in the repository inventory. Recent commits concern desktop presentation and the Dream Journal; they do not establish a previous TUI review cycle.

## What already exists

| Existing code | Finding and reuse |
| --- | --- |
| `src-tauri/src/main.rs:5` | Runs rename migration, dispatches recognized headless commands, otherwise opens desktop. Add explicit TUI routing here or through the existing CLI parser. |
| `headless.rs:65`, `:75` | CLI command recognition is separate from Clap parsing; both must recognize the new command. |
| `headless.rs:1040` | Opens AppState and a Tokio runtime without creating a window; reuse this lifecycle. |
| `lib.rs:120`, `:153` | AppState owns SQLite, HTTP, MCP, cancellation and approval maps. Its constructor is usable without a window, but is crate-private. |
| `headless.rs:1160` | Existing prompt preparation handles workspace, session, profile, project, model and attachments. Extract only the common session operations required by v1. |
| `headless.rs:1258` | Headless runs use Unattended policies, denying Ask calls and rejecting edits by default. The TUI must instead use the interactive `agent::run` path. |
| `agent.rs:34`, `:721` | ChatEvent already describes streaming, tool approvals, plans, changesets, limits and completion. Reuse these events and the same agent loop. |
| `lib.rs:1103` | stop_chat cancels runs and unblocks pending tool, changeset and plan decisions. Reuse; do not implement a second cancellation protocol. |
| `lib.rs:1144`, `:1162`, `:2908` | Plan, tool and changeset decisions live in Tauri command wrappers. Extract ordinary Rust functions and leave thin wrappers for desktop. Preserve offline changeset resolution and verification. |
| `headless.rs:1560`, `:1570` | MCP startup/shutdown helpers already exist. Share lifecycle and show startup failures in the terminal. |
| `db.rs:685` | SQLite uses WAL. This helps concurrency but does not provide cross-process ownership of an active conversation. |

Paths in the table are relative to `src-tauri/src/` unless otherwise stated.

## Tauri coupling

Headless is windowless, not Tauri-free:

- Cargo.toml unconditionally includes Tauri and plugins; build.rs unconditionally invokes tauri-build.
- agent.rs accepts `tauri::ipc::Channel<ChatEvent>`. headless.rs constructs channels and inspects serialized InvokeResponseBody JSON.
- goal.rs and bakeoff.rs also construct agent channels. Any event-interface change must adapt these callers and tests.
- lib.rs mixes state, shared preferences/helpers, command adapters and desktop startup in one large module. The agent also calls crate-level effective_prefs and title_from helpers.
- computer/mod.rs stores an AppHandle; overlay, menu, menubar, quickask and links contain desktop integration. Agent code directly references computer-use capabilities.

Therefore a clean standalone core needs a broader dependency audit, feature boundaries for desktop-only capabilities, and packaging changes. It is a later milestone, not an implied benefit of v1.

## Proposed architecture

```text
Desktop commands -----+
                      +--> shared session/control functions --> AppState
TUI input/actions ----+                                      --> agent::run
                                                                  |
                                                         typed ChatEvent sink
                                                            /           \
                                                  Tauri adapter       TUI queue
                                                                        |
                                                                  UI state/render
```

Introduce a small typed event sink with a desktop Channel adapter and a terminal adapter. Preserve existing serialized event names and payloads. Adapt goal/bakeoff callers without rewriting their orchestration. Keep this interface narrow; no daemon, HTTP server or new IPC protocol.

Extract shared controls into a runtime/session module within the current crate. Avoid giving the UI direct access to AppState's mutexes. Separate session preparation, execution, and responding to decisions so the render loop remains responsive while the agent awaits approval.

Choose the terminal rendering library during implementation after checking current APIs and compatibility; Rust keeps the UI close to the existing engine. This inspection did not evaluate third-party TUI libraries.

## First-release experience

- `outrein tui [--model KEY] [--conversation ID] [--workspace DIR]`, with existing data-directory override support. New sessions default to the current directory; resumed sessions retain their saved workspace unless explicitly changed.
- Scrollable transcript, multiline composer, visible model/workspace, run status, tool results and errors. Keep reasoning collapsed by default.
- `/model`, `/new`, `/resume`, `/help`, `/quit`; use existing backend/model discovery and conversation persistence. No separate settings database.
- One active foreground run. Disable model/session changes during a run; cancellation remains available.
- Context-appropriate tool decisions, including folder and branch prompts. Show exact command/arguments and scope; never silently map specialized approvals to generic Allow.
- Review staged diffs and apply/reject the changeset; support plan approval/rejection so existing preferences cannot strand a run. Defer in-terminal plan editing and per-hunk selection.
- Escape cancels the current run through shared stop logic. Ctrl-C cancels while active and exits while idle. Shutdown resolves pending decisions, stops MCP and restores the terminal.
- Terminal capability policy excludes computer use and unsupported visual workflows for this session, including inherited settings. Do not change global desktop preferences. Enforcement must cover dispatch as well as advertised tool definitions.
- Require a TTY for interactive mode; explain how to use existing `run --jsonl` for redirected input/output.

## Milestones and acceptance gates

### 1. Shared runtime boundary

Extract typed event delivery, decision controls, data-directory resolution and reusable startup/shutdown. Keep current desktop command signatures and CLI JSON schema stable. Add an explicit per-session capability policy for terminal mode.

Gate: desktop and headless tests pass; a fake event consumer can run an interactive turn, answer an approval, and cancel every waiting state. Goal and bakeoff event adapters retain behavior.

### 2. Terminal shell and read-only chat

Add `tui/` modules for lifecycle, state, input and rendering, plus CLI routing and dependency declarations. Start with tools disabled while validating streaming and session persistence. Support resize, Unicode, paste, narrow terminals and transcript scrolling. Restore terminal state on normal exit, errors and recoverable panics; document that abort/SIGKILL cannot guarantee cleanup.

Gate: a local model streams into a saved conversation; resume reconstructs history; disconnected providers show a recoverable error; no desktop window opens.

### 3. Interactive coding workflow

Enable supported tools, MCP, plan decisions and staged changeset review using shared controls. Display step-limit continuation explicitly. Rehydrate unresolved changesets from storage, and report expired in-memory approvals rather than presenting stale buttons.

Gate: prompt -> approve command -> inspect staged diff -> apply/reject -> next turn works end to end; cancel works during streaming and each decision state.

### 4. Compatibility and release

Document terminal invocation from the existing Mac bundle and development build. Add terminal smoke coverage to CI. Verify the unchanged no-argument desktop launch and existing CLI exit codes/output schema. Keep macOS as the first supported release target; do not imply Linux support merely because no window opens.

Before release, settle active-session ownership across desktop/TUI processes. Process-local running maps are insufficient: use a shared lease/lock or reject a conflicting session reliably. Test crash recovery and stale lock handling. Do not allow simultaneous writes to the same conversation by assumption.

## Test diagram and failure handling

```text
CLI route [parser regression]
  +-- no TTY -> actionable error [process test]
  +-- startup -> DB/backend/MCP failure [integration tests]
  +-- new/resumed session [temporary DB tests]
       +-- stream -> finish/error/disconnect [fake provider + reducer tests]
       +-- tool approval -> allow/deny/expired [control tests]
       +-- plan -> approve/reject/cancel [control tests]
       +-- edits -> apply/reject/conflict/verify failure [filesystem tests]
       +-- limit -> explicit continue [integration test]
       +-- cancel/exit -> unblock waits + cleanup [PTY tests]
       +-- second process -> reject conflict/recover lease [process tests]
UI input -> paste/Unicode/resize/scroll [render and PTY tests]
```

Use Rust tests appropriate to this repository, not the review template's JS/Rails examples. Fake providers and temporary databases make tests deterministic; add one manual real-model smoke run. No prompt changes are planned. Capability filtering still requires tool-availability regression coverage.

| Failure | Planned handling and coverage |
| --- | --- |
| Provider disconnect or malformed stream | Visible error, return to composer, retain saved history; fake-provider integration test. |
| Approval arrives after cancellation | Reject stale decision by ID; do not unblock a newer run; race test. |
| Renderer/event consumer closes | Cancel run and resolve pending waits; disconnect integration test. |
| MCP startup hangs or fails | Bounded startup/shutdown, visible server failure, responsive UI; fake-server test. |
| File changes after diff shown | Preserve shared changeset conflict detection, show conflict; filesystem integration test. |
| SQLite contention or duplicate session run | Bounded error/retry handling plus shared ownership protection; two-process test. |
| Tool output contains terminal escape sequences | Sanitize untrusted rendered text; render test. |
| Output floods event queue | Coalesce text deltas, bound rendered history, preserve decision/completion events; stress test. |
| Terminal exits while raw mode is active | RAII cleanup and exit-path PTY coverage; abort/kill limitation documented. |

These are planned tests, not verified guarantees. None have been executed for this documentation-only change. Silent loss of approvals/completion events or a run left waiting after UI exit is a release blocker.

## Performance and code quality

Batch redraws rather than redrawing for every token. Keep provider calls and tools off the input/render path. Do not hold SQLite locks across awaits. Page older history and cap rendered tool output while preserving full persisted results. Define queue overflow behavior explicitly; bounded memory must not discard approvals or final state.

Put the event/decision lifecycle diagram beside the runtime adapter and the terminal lifecycle diagram beside the TUI state reducer. Keep desktop, CLI and TUI on one implementation of approval semantics.

## NOT in scope

- Full Tauri-free core/workspace extraction: broad dependency move, deferred until the new boundary is exercised.
- Standalone installer and default bare-command TUI: preserve existing desktop launch semantics in v1.
- Linux/Windows support: separate build and tool-capability validation required.
- Fingerprints, comparison dashboards, lineage and research visualizations: desktop remains the initial interface.
- Terminal computer use and image workflows: require additional preview and platform integration.
- New agent loop, model/provider stack, daemon or JSON bidirectional protocol: existing in-process services suffice.
- Multiple simultaneous TUI runs, per-hunk editing and rich settings management: defer to keep interactive coding complete and manageable.

## Review status and decisions

Scope challenge completed; the user approved staging `outrein tui` inside the current crate. Full Tauri-free workspace extraction remains deferred.

Architecture concerns identified: event transport, decision-service extraction, desktop capability policy and cross-process session ownership. Code-quality focus: avoid duplicating session setup and decision semantics. Test diagram produced; coverage is planned, not implemented. Performance focus: queue bounds and redraw batching. NOT in scope and existing-code inventory written. No TODOS.md changes made; deferred work is recorded here. Interactive review and library selection remain open.
