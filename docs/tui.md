# Terminal interface (preview)

Run interactive coding conversations in the existing Outrein executable:

```sh
cargo run --manifest-path src-tauri/Cargo.toml -- tui --model ollama::YOUR_MODEL
# Or, after installing a build containing the TUI:
/Applications/Outrein.app/Contents/MacOS/outrein tui --model ollama::YOUR_MODEL
# After Outrein › Install Command Line Tool…:
# outrein tui --model ollama::YOUR_MODEL
```

Run `outrein tui` without a model flag to start with the searchable model picker. Use `outrein list models` to find model keys for a direct launch. `tui --help` lists flags. Terminal flags follow `tui`; existing headless commands and bare desktop launch are unchanged. This preview targets macOS and still builds with Tauri.

New sessions use the current directory. Pass `--workspace DIR` to choose another directory. Resume with `--conversation ID`; the saved model and workspace are retained unless explicitly overridden. The terminal uses the same data directory as desktop. `--data-dir DIR` or `OUTREIN_DATA_DIR` selects an isolated store. `--no-tools` disables tools for the entire terminal session.

## Interaction

A live activity row shows model preparation, waiting, thinking, reply streaming, tool work and review states, with elapsed time. The spinner animates even before the first token arrives; approval prompts use a steady marker so it is clear when Outrein needs you. Only the activity area refreshes on animation ticks. Pip follows the same underlying events without exposing reasoning content.


- Enter sends; Alt+Enter adds a newline. Pasting multiline text never sends it automatically.
- Left/Right, Home/End and Up/Down move the cursor; Ctrl/Alt+Left/Right move by word. Editing treats composed characters and emoji as whole graphemes.
- Ctrl+W deletes the previous word, Ctrl+K deletes to the end of the line, and Ctrl+U clears the draft. Ctrl+A/E move to line start/end.
- Up/Down at the first/last line navigate this terminal process's prompt history. Moving forward past the newest entry restores the unsent draft. History holds up to 100 prompts and is not written to a separate file.
- Tab completes an unambiguous slash command or lists matching commands.
- Ctrl+P or `/models` opens model selection. Ctrl+R or `/sessions` opens session selection. Type to search, use arrows to choose, Enter to select and Escape to return. Your composer draft survives opening, closing and selecting in a picker. Model selection has loading, empty and error states; Ctrl+R inside the model picker retries discovery.
- `/model KEY`, `/resume ID` and `/new` remain available for direct navigation. Switching model/session is disabled while a task or approval is active.
- Tool calls appear as compact cards with success/failure status and a short result preview. Ctrl+O opens the pending or latest call's full arguments, diff and result; `/tools` lists up to 32 recent calls. Arrow keys/Page Up/Page Down scroll details; Escape returns to the list, then to the conversation. The full saved conversation remains available through `outrein transcript ID`.
- Page Up / Page Down scroll the transcript. Reasoning content is not displayed, but the activity row indicates thinking.
- `/help` lists commands; `/quit` exits. Escape or Ctrl-C dismisses an open picker first. Outside a picker, Escape or Ctrl-C cancels an active job; a second press aborts waiting. Ctrl-C while idle exits.
- `/approve` allows a pending tool call once; `/deny` refuses it. For a branch prompt, `/approve` creates the proposed branch and `/stay` keeps the current one. Inspecting a tool never approves it.
- Plans and staged changesets also use `/approve` and `/deny`. Diff review applies or rejects the entire changeset. Pending saved changesets reappear when resuming a conversation.
- If you press Enter on a draft while a task or decision is still pending, the draft stays in the composer rather than being discarded.

Use `NO_COLOR=1 outrein tui ...` to disable accent colors. The layout and selection markers remain available without color.

Terminal sessions always stage built-in file edits for review. Shell commands and external MCP tools can still change files directly, subject to existing approval rules. Computer-use and built-in image tools are excluded from model tool definitions and refused at execution, even if desktop settings enable them. These restrictions do not change saved desktop preferences.

## Pip

Open **Ctrl+G** or `/pip settings` during a session. The panel shows the active source, editing scope, file path, and seven cycle timings. ↑/↓ selects a row; ←/→ or −/+ adjusts it by 50 ms; Tab (or `g`) switches global/workspace drafts without losing edits. `D` resets the selected draft to defaults, `s` saves that scope, `R` reloads it from disk, and Esc closes/discards unsaved edits. Saved changes apply through automatic reload; workspace overrides still take precedence. If a file changes externally, saving is blocked until `R` reloads it. Ctrl+G preserves the composer draft, and model/tool work continues while the panel is open.

Run `outrein tui --pip-preview --pip iterm` in iTerm2 for an offline preview. No database, model, or tools are opened. The preview starts with sprite and text side by side and a looping 13.2-second demo: idle, thinking, tool work, a tool result while work continues, streaming reply, and completion. Press `a` to stop/restart the demo and `b` to toggle comparison (requires 44 columns). Manual state or gesture keys stop the demo. Use arrows or 1–4 for idle/thinking/working/listening, Tab for a single sprite/text view, `w`/`n`/`d` for wake/nod/done, `r` to toggle reduced motion, and `q` or Esc to exit. Space (or `p`) pauses/resumes both animations and the demo timeline. `.` pauses, leaves the demo in manual mode, and jumps directly to the next sprite pose (including across idle holds). Enable motion with `r` before stepping. `-`/`+` select 0.25×, 0.5×, 1×, 2×, or 4× speed; `0` restores 1×. The status shows playback state, speed, and simulated time. Stepping is independent of speed. Press `t` to select idle/listening/thinking/working/wake/nod/done timing, then `[`/`]` to adjust its full cycle by 50 ms (100–10000 ms). Both previews update together. `g` switches the editing scope between global and workspace, discarding unsaved edits. `G` carries the current draft to global scope without discarding it; press `s` to save it globally. `s` saves the selected scope. Global timings live at `pip-timings.json` in Outrein's data directory (honoring `--data-dir`/`OUTREIN_DATA_DIR`); workspace overrides live at `outrein-pip-timings.json` in the selected workspace. Preview starts in workspace scope if an override exists, otherwise global. Existing project files remain valid overrides.

Normal TUI sessions resolve timings as workspace override → global → built-in defaults. `--workspace` selects the project; resumed sessions use their stored workspace. Without an explicit workspace, new sessions use the launch directory. Files replace the entire timing set rather than merging individual values. `--pip-default-timings` bypasses both files without changing them.

For a persistent reset, choose the scope with `g`, press `D`, then `s` to save built-in defaults. In workspace scope, `i` restores global inheritance immediately by renaming the override to a uniquely named `.bak` file beside it. Invalid files report an error; use `--pip-default-timings` to open preview and repair either scope. The activity footer shows the active timing source: defaults, global, or workspace. `/pip` shows the source and full file path, including in compact layouts. The TUI checks both saved files every 500 ms and applies changes after two stable samples, including creation, deletion, and atomic file replacement. Switching sessions or workspaces refreshes the lookup automatically. A four-second footer notice confirms an update; invalid edits retain current timings and show a brief notice once per changed file. Changes to a shadowed global file do not produce an update notice. `--pip-default-timings` disables automatic reload until `/pip reload` is requested. `/pip reload` also immediately reloads saved timings for the current session workspace without restarting, including while tools run or approval is pending. Invalid files leave the current timings and source unchanged. Reload explicitly ends a `--pip-default-timings` bypass and reads saved files again. Desktop and headless behavior is unchanged. The preview uses the production renderer and gesture cooldowns. Unknown terminals use the normal text fallback.

Pip now sits beside the activity status. The terminal embeds the existing [`src/art/pip/pip.png`](../src/art/pip/pip.png) pixel atlas; it does not generate new art, run an image engine, or require a separate asset installation. The larger illustrated atlas remains a desktop asset for now.

| State | When | Animation from the native pixel sheet |
| --- | --- | --- |
| Idle | No task is running | Blink near the end of a 4.4-second cycle |
| Thinking | Waiting for the model, reasoning or streaming a reply | Four frames over 1.6 seconds |
| Working | Tool activity, applying decisions, or other background work | Four frames over 640 milliseconds |
| Listening | A tool, plan or changeset awaits your decision | Four frames over 1.4 seconds |

Thinking/working changes settle for 240 ms before changing pose, preserving the animation phase. Repeated tokens do not restart the cycle. Tool batches stay in working mode until all recorded calls return; status text still updates immediately.

Pip also has brief, event-driven gestures in sprite and text modes:

- A 600 ms wake-up when work starts.
- A 480 ms acknowledgment for successful tool results, with a 1.2-second cooldown so bursts do not trigger repeated nods.
- An 840 ms completion flourish after a successful job, then a return to idle.

Gestures do not queue up. Approval interrupts them immediately, and reduced motion disables them. Small-window compact faces stay still.

```sh
outrein tui --pip auto              # default
outrein tui --pip text              # animated ASCII Pip, no image escapes
outrein tui --pip kitty             # explicitly use the Kitty graphics protocol
outrein tui --pip iterm             # explicitly use iTerm2 inline PNGs
outrein tui --pip off               # keep status text without Pip
outrein tui --reduce-motion         # freeze Pip and the spinner; status still updates
```

`OUTREIN_TUI_PIP` and `OUTREIN_TUI_REDUCE_MOTION` provide the same settings. `--pip-still` is an alias for `--reduce-motion`. These options do not modify desktop Pip preferences.

Auto mode recognizes Kitty (`TERM=xterm-kitty` or `KITTY_WINDOW_ID`), Ghostty (`TERM_PROGRAM=ghostty`) and iTerm2 (`TERM_PROGRAM=iTerm.app`). Other terminals, including Apple Terminal, use animated ASCII Pip. Under tmux or screen, auto mode also chooses text; Outrein does not configure multiplexer image passthrough. Identification is conservative and based on environment hints, not a capability probe. If a known terminal has images disabled or is misidentified, use `--pip text`.

iTerm2 may ask permission to display `pip.png`, depending on its settings. If image display is blocked or prompts interrupt animation, restart with `--pip text`; Outrein does not change terminal security preferences.

Rendering buffers complete frames, hides the cursor until it returns to the composer, and uses synchronized updates on terminals that support them. Streaming text and typing preserve an unchanged avatar instead of clearing and retransmitting it. Animation uses a 33 ms clock; the text bird keeps its body and feet anchored, with held eye and wing poses rather than changing its silhouette.

Pip occupies eight columns and four rows in the activity area. Small windows (under 32 columns or ten rows) use a compact text face. Pickers temporarily hide Pip so images cannot obscure choices, and closing a picker restores her. `NO_COLOR` remains compatible with the ASCII fallback.

The [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/) renderer uploads each used PNG frame once, reuses cached pixels, suppresses terminal responses, and deletes only its own image IDs on exit. The [iTerm2 image protocol](https://iterm2.com/documentation-images.html) renderer replaces the inline PNG at the same location. Both preserve the composer cursor and avoid placing images at the bottom edge where they could scroll the screen. Normal exit and panic cleanup restore the terminal; forced termination cannot guarantee cleanup.

## Runtime and limits

The interface consumes typed agent events and uses the same approval, plan and changeset controls as desktop. A bounded event queue stops the turn with a visible error if the renderer cannot keep up. The displayed transcript is capped; complete saved messages remain in SQLite. Very large diffs may exceed that display cap; use desktop review for those changesets.

Updated clients acquire an OS-backed per-conversation run lock. A simultaneous run in desktop, headless or another terminal is refused, and the OS releases the lock on exit or crash. Older installed builds do not participate in this locking protocol. Different conversations can still target the same workspace; the lock does not serialize arbitrary workspace writes.

MCP startup has a ten-second bound and reports server failures; shutdown has a three-second bound. Normal exit, errors and panic reporting restore terminal mode. Forced termination such as SIGKILL cannot run cleanup; `reset` restores the terminal if needed.

This first interface does not include image previews, in-terminal plan editing, per-hunk review, settings editing, mouse navigation or research dashboards. Rendering uses text, Unicode markers and optional color accents. Pip can use terminal images, as described above. Use the desktop app for those workflows.

## Verification

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib tui::
cargo test --manifest-path src-tauri/Cargo.toml --lib terminal_
cargo test --manifest-path src-tauri/Cargo.toml --lib headless
cargo build --manifest-path src-tauri/Cargo.toml --bin outrein
python3 scripts/tui-smoke.py
python3 scripts/tui-pip-smoke.py
```

The smoke test exercises composer edits/history, model and session selection, detail inspection, approvals, streaming and cleanup using an isolated fake Ollama server and a pseudo-terminal; it does not use installed models or the user's database.

The Pip smoke test checks automatic/text fallback, idle blinking, thinking transitions, reduced motion, valid PNG protocol payloads, small-window fallback, and exit cleanup. A pseudo-terminal validates protocol output, not visual image rendering.
