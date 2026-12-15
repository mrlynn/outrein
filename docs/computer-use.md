# Computer use

The agent can read another Mac app that is open on your screen, then press, type, scroll, pick menu items and open apps. It is off by default. This covers parts 1 and 2 of [the plan](plan-computer-use.md). The agent works from the accessibility tree and never takes screenshots yet.

## Turning it on

1. Settings › Agent & Tools › Computer use › **Let the agent use other apps**.
2. **Open Privacy Settings** and switch on OpenHarness under Accessibility. macOS ties this to the app's signature. Builds are ad-hoc signed, so after each rebuild you may have to switch it off and on again.
3. Optionally allow an app in every chat (pick it from the open apps). Otherwise the agent asks the first time it wants an app in a chat: **Allow once**, **Allow for this chat**, **Always allow** or **Deny**.

## Tools

| Tool | Default | What it does |
|---|---|---|
| `ui_read(app, filter?, menus?)` | Allow | A numbered outline of the app's windows, such as `[e6] button "7"`. Refs stay the same across reads while the element stays put. Up to about 3,000 tokens. Use `filter` to narrow a long window. |
| `ui_click(ref)` | Ask | Presses the element (`AXPress`), or clicks its middle when it has no press action, and reports what changed, such as `[e1] text "0" → text "7"`. |
| `ui_type(text, ref?, replace?)` | Ask | Focuses the field and types (key events with Unicode text, sent to the app), or replaces its value. Never into password fields. |
| `ui_key(keys)` | Ask | `return`, `tab`, `down`, `cmd+s`, `cmd+shift+z`. App switching, Spotlight, Force Quit, lock screen and screenshot shortcuts are refused. |
| `ui_scroll(direction, amount?, ref?)` | Ask | Scrolls at the element or the window's middle. |
| `ui_menu(path)` | Ask | `File > Export…`, matched by title, ignoring "…". |
| `open_app(app)` | Ask | Opens an installed app by name or bundle id and waits for it. |

Settings › Computer use › **Ask before** decides when actions ask: every action (the default), only risky ones (typing, shortcuts with ⌘ or ⌃, Return, and presses or menu picks named like Send, Delete, Buy or Quit), or nothing once the app is allowed. A tool you set to Allow or Ask yourself in the tools table keeps that setting.

## Safety

- Password fields are listed without their value.
- These are never usable, whatever you allow: OpenHarness itself, System Settings, Keychain Access, Passwords, terminals (Terminal, iTerm, Ghostty, Warp, kitty, Alacritty, WezTerm), Script Editor, Automator, Shortcuts, Installer, and password managers. The list is `computer::NEVER`.
- Not offered to goals, project threads, subagents or headless runs.
- While a chat is using an app, the menu bar says so and has **Stop Using Apps**, and **Esc anywhere** stops the run.
- A click-through frame is drawn around the app's window with "OpenHarness is using Notes · Esc to stop" below it. You can turn it off in Settings.
- If you click inside that window, or type while the app is in front, the agent's next action is refused with "Paused". It then tells you where it stopped and asks whether to go on.
- The agent's own events carry a marker, so the watcher can tell them from yours. A mouse click puts the pointer back where it was.

## Testing on a Mac

The macOS test drives the real Calculator. Run it from a terminal app that has Accessibility access:

```sh
cd src-tauri
cargo test --lib computer::mac_e2e -- --ignored --nocapture
```

`calculator_adds_seven_and_two` presses 7 + 2 =. `textedit_types_and_reads_back` opens TextEdit, presses ⌘N, types a line and reads it back.

Preview screens: `?preview=1#computer-ask`, `#computer-press`, `#computer-run`, `#computer-type`, `#computer-use` (add `&trusted=1` for the granted state). The overlay on its own is `?overlay=1&app=Notes`.
